// SPDX-License-Identifier: GPL-2.0
/*
 * OMEN HyperX 4-Zone RGB Lighting Platform Driver
 * Designed specifically for HP HyperX OMEN 15-ga0xxx (Board 8EDC)
 *
 * Authored by Amish (@BlackFeather-git).
 * ZERO fan interference, ZERO thermal registers, pure WMI lighting driver.
 */

#define pr_fmt(fmt) "omen_hyperx_rgb: " fmt

#include <linux/acpi.h>
#include <linux/ctype.h>
#include <linux/init.h>
#include <linux/jiffies.h>
#include <linux/kernel.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/pm.h>
#include <linux/ratelimit.h>
#include <linux/slab.h>
#include <linux/string.h>
#include <linux/sysfs.h>
#include <linux/wmi.h>

MODULE_AUTHOR("Amish (@BlackFeather-git)");
MODULE_DESCRIPTION("Platform driver for HP OMEN / HyperX 4-Zone RGB Keyboard");
MODULE_VERSION("0.1.0");
MODULE_LICENSE("GPL");

#define HPWMI_BIOS_GUID "5FB7F034-2C63-45E9-BE91-3D44E2C707E4"
#define HPWMI_FOURZONE  0x020009
#define DEDUP_WINDOW_JIFFIES (2 * HZ)

enum hp_wmi_query {
	QUERY_GET_PLATFORM_INFO = 1,
	QUERY_COLOR_GET         = 2,
	QUERY_COLOR_SET         = 3,
	QUERY_STATUS            = 4,
	QUERY_SET_BRIGHTNESS    = 5,
	QUERY_APPLY_FOURZONE    = 11,
	QUERY_MODE_STATUS       = 12,
};

struct bios_args {
	u32 signature;
	u32 command;
	u32 commandtype;
	u32 datasize;
	u8 data[128];
} __packed;

struct bios_return {
	u32 sigpass;
	u32 return_code;
} __packed;

struct rgb_color {
	u8 r;
	u8 g;
	u8 b;
};

/* Global hardware state protected by omen_rgb_lock */
static DEFINE_MUTEX(omen_rgb_lock);

static struct rgb_color zones[4] = {
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00}
};

static u8 current_brightness = 100;

/* Frame deduplication cache to avoid redundant WMI calls at 30 FPS */
static struct rgb_color hw_zones[4];
static u8 hw_brightness = 0xFF;
static bool hw_cache_valid;
static unsigned long last_apply_jiffies;

static char raw_last_result[256] = "none\n";
static struct platform_device *pdev;

static inline int encode_outsize_for_pvsz(int outsize)
{
	if (outsize > 4096)
		return -EINVAL;
	if (outsize > 1024)
		return 5;
	if (outsize > 128)
		return 4;
	if (outsize > 4)
		return 3;
	if (outsize > 0)
		return 2;
	return 1;
}

/* Must be called with omen_rgb_lock held */
static int hp_wmi_perform_query(int query, u32 command, void *buffer,
				int insize, int outsize)
{
	int mid, actual_outsize;
	struct bios_return *bios_return;
	union acpi_object *obj;
	acpi_status status;
	struct bios_args args = {
		.signature = 0x55434553, /* "SECU" */
		.command = command,
		.commandtype = query,
		.datasize = insize,
		.data = {0},
	};
	struct acpi_buffer input = { sizeof(struct bios_args), &args };
	struct acpi_buffer output = { ACPI_ALLOCATE_BUFFER, NULL };
	int ret = 0;

	if (insize < 0 || outsize < 0)
		return -EINVAL;

	mid = encode_outsize_for_pvsz(outsize);
	if (mid < 0)
		return mid;

	if ((size_t)insize > sizeof(args.data))
		return -EINVAL;

	if (insize > 0 && buffer)
		memcpy(&args.data[0], buffer, insize);

	status = wmi_evaluate_method(HPWMI_BIOS_GUID, 0, mid, &input, &output);
	if (ACPI_FAILURE(status)) {
		pr_err_ratelimited("wmi_evaluate_method query %d failed: 0x%x\n",
				   query, status);
		return -EIO;
	}

	obj = output.pointer;
	if (!obj)
		return -EINVAL;

	if (obj->type != ACPI_TYPE_BUFFER) {
		pr_warn_ratelimited("Query %d returned non-buffer obj type %d\n",
				    query, obj->type);
		ret = -EINVAL;
		goto out_free;
	}

	if (obj->buffer.length < sizeof(*bios_return)) {
		pr_warn_ratelimited("Query %d returned short buffer (%u < %zu)\n",
				    query, obj->buffer.length, sizeof(*bios_return));
		ret = -EINVAL;
		goto out_free;
	}

	bios_return = (struct bios_return *)obj->buffer.pointer;
	if (bios_return->return_code) {
		pr_warn_ratelimited("Query %d returned BIOS error code 0x%x\n",
				    query, bios_return->return_code);
		ret = -EIO;
		goto out_free;
	}

	if (!outsize || !buffer)
		goto out_free;

	if (obj->buffer.length <= sizeof(*bios_return)) {
		memset(buffer, 0, outsize);
		goto out_free;
	}

	actual_outsize = min(outsize, (int)(obj->buffer.length - sizeof(*bios_return)));
	memcpy(buffer, obj->buffer.pointer + sizeof(*bios_return), actual_outsize);
	if (outsize > actual_outsize)
		memset((u8 *)buffer + actual_outsize, 0, outsize - actual_outsize);

out_free:
	kfree(obj);
	return ret;
}

/*
 * Apply current zones[] and current_brightness to hardware.
 * Must be called with omen_rgb_lock held.
 * If @force is false, skips the WMI call if identical state was pushed within 2s.
 */
static int apply_lighting_locked(bool force)
{
	u8 packet[128];
	u8 clamped_b = (current_brightness > 100) ? 100 : current_brightness;
	unsigned long now = jiffies;
	int i, ret;

	if (!force && hw_cache_valid &&
	    time_before(now, last_apply_jiffies + DEDUP_WINDOW_JIFFIES) &&
	    hw_brightness == clamped_b &&
	    memcmp(zones, hw_zones, sizeof(zones)) == 0) {
		return 0;
	}

	memset(packet, 0, sizeof(packet));
	packet[0] = 0x01;      /* Target: 1 = Four-Zone Keyboard */
	packet[1] = 0x00;      /* Effect: 0 = Static */
	packet[2] = 0x00;      /* Options */
	packet[3] = clamped_b; /* Brightness 0..100 */
	packet[4] = 0x00;
	packet[5] = 0x00;
	packet[6] = 0x04;      /* Zone Count: 4 */

	for (i = 0; i < 4; i++) {
		int pos = 7 + (i * 3);

		packet[pos + 0] = zones[i].r;
		packet[pos + 1] = zones[i].g;
		packet[pos + 2] = zones[i].b;
	}

	ret = hp_wmi_perform_query(QUERY_APPLY_FOURZONE, HPWMI_FOURZONE,
				   packet, sizeof(packet), 4);
	if (ret == 0) {
		memcpy(hw_zones, zones, sizeof(zones));
		hw_brightness = clamped_b;
		hw_cache_valid = true;
		last_apply_jiffies = now;
	}

	return ret;
}

static void run_lighting_diagnostics_locked(void)
{
	u8 buf[128];
	int ret;

	pr_info("=== STARTING LIGHTING HARDWARE DIAGNOSTICS ===\n");

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(1, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 1 (Info) ret=%d, data: %*ph\n", ret, 4, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(4, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 4 (Status) ret=%d, data: %*ph\n", ret, 4, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(2, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 2 (Colors 0..39) ret=%d, data: %*ph\n", ret, 40, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(6, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 6 ret=%d, bytes 0..39: %*ph\n", ret, 40, buf);
	pr_info("DIAG: Subcmd 6 bytes 40..79: %*ph\n", 40, buf + 40);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(8, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 8 ret=%d, bytes 0..39: %*ph\n", ret, 40, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(10, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 10 ret=%d, data: %*ph\n", ret, 4, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(11, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 11 ret=%d, data: %*ph\n", ret, 4, buf);

	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(12, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 12 ret=%d, data: %*ph\n", ret, 4, buf);

	pr_info("=== DIAGNOSTICS COMPLETE ===\n");
}

/* Parse 6-char hex RRGGBB, tolerating leading '#' and surrounding whitespace */
static int parse_hex_color(const char *buf, struct rgb_color *col)
{
	char clean[8];
	unsigned long val;
	int i = 0, ret;

	while (isspace(*buf) || *buf == '#')
		buf++;

	if (buf[0] == '0' && (buf[1] == 'x' || buf[1] == 'X'))
		buf += 2;

	while (isxdigit(buf[i]) && i < 7) {
		clean[i] = buf[i];
		i++;
	}
	clean[i] = '\0';

	/* Reject if not 6 hex digits or if trailing non-whitespace garbage exists */
	if (i != 6 || (buf[i] != '\0' && !isspace(buf[i])))
		return -EINVAL;

	ret = kstrtoul(clean, 16, &val);
	if (ret)
		return ret;

	col->r = (val >> 16) & 0xFF;
	col->g = (val >> 8) & 0xFF;
	col->b = val & 0xFF;
	return 0;
}

/* Sysfs: zones - atomic 4-zone write "RRGGBB RRGGBB RRGGBB RRGGBB" in 1 WMI call */
static ssize_t zones_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	ssize_t len;

	mutex_lock(&omen_rgb_lock);
	len = sysfs_emit(buf, "#%02X%02X%02X #%02X%02X%02X #%02X%02X%02X #%02X%02X%02X\n",
			 zones[0].r, zones[0].g, zones[0].b,
			 zones[1].r, zones[1].g, zones[1].b,
			 zones[2].r, zones[2].g, zones[2].b,
			 zones[3].r, zones[3].g, zones[3].b);
	mutex_unlock(&omen_rgb_lock);

	return len;
}

static ssize_t zones_store(struct device *dev, struct device_attribute *attr,
			   const char *buf, size_t count)
{
	char h0[16], h1[16], h2[16], h3[16];
	struct rgb_color c0, c1, c2, c3;
	int ret;

	if (sscanf(buf, "%15s %15s %15s %15s", h0, h1, h2, h3) != 4)
		return -EINVAL;

	if (parse_hex_color(h0, &c0) || parse_hex_color(h1, &c1) ||
	    parse_hex_color(h2, &c2) || parse_hex_color(h3, &c3))
		return -EINVAL;

	mutex_lock(&omen_rgb_lock);
	zones[0] = c0;
	zones[1] = c1;
	zones[2] = c2;
	zones[3] = c3;
	ret = apply_lighting_locked(false);
	mutex_unlock(&omen_rgb_lock);

	return ret ? ret : count;
}
static DEVICE_ATTR_RW(zones);

/* Sysfs: all */
static ssize_t all_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	ssize_t len;

	mutex_lock(&omen_rgb_lock);
	len = sysfs_emit(buf, "#%02X%02X%02X\n", zones[0].r, zones[0].g, zones[0].b);
	mutex_unlock(&omen_rgb_lock);

	return len;
}

static ssize_t all_store(struct device *dev, struct device_attribute *attr,
			 const char *buf, size_t count)
{
	struct rgb_color col;
	int ret = parse_hex_color(buf, &col);

	if (ret)
		return ret;

	mutex_lock(&omen_rgb_lock);
	zones[0] = col;
	zones[1] = col;
	zones[2] = col;
	zones[3] = col;
	ret = apply_lighting_locked(true);
	mutex_unlock(&omen_rgb_lock);

	return ret ? ret : count;
}
static DEVICE_ATTR_RW(all);

/* Sysfs: individual zones */
#define ZONE_ATTR_RW(num) \
static ssize_t zone##num##_show(struct device *dev, struct device_attribute *attr, char *buf) \
{ \
	ssize_t len; \
	mutex_lock(&omen_rgb_lock); \
	len = sysfs_emit(buf, "#%02X%02X%02X\n", zones[num].r, zones[num].g, zones[num].b); \
	mutex_unlock(&omen_rgb_lock); \
	return len; \
} \
static ssize_t zone##num##_store(struct device *dev, struct device_attribute *attr, \
				 const char *buf, size_t count) \
{ \
	struct rgb_color col; \
	int ret = parse_hex_color(buf, &col); \
	if (ret) \
		return ret; \
	mutex_lock(&omen_rgb_lock); \
	zones[num] = col; \
	ret = apply_lighting_locked(true); \
	mutex_unlock(&omen_rgb_lock); \
	return ret ? ret : count; \
} \
static DEVICE_ATTR_RW(zone##num)

ZONE_ATTR_RW(0);
ZONE_ATTR_RW(1);
ZONE_ATTR_RW(2);
ZONE_ATTR_RW(3);

/* Named zone aliases */
static DEVICE_ATTR(wasd, 0644, zone0_show, zone0_store);
static DEVICE_ATTR(left, 0644, zone1_show, zone1_store);
static DEVICE_ATTR(center, 0644, zone2_show, zone2_store);
static DEVICE_ATTR(right, 0644, zone3_show, zone3_store);

/* Sysfs: brightness (0 - 100) */
static ssize_t brightness_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	ssize_t len;

	mutex_lock(&omen_rgb_lock);
	len = sysfs_emit(buf, "%u\n", current_brightness);
	mutex_unlock(&omen_rgb_lock);

	return len;
}

static ssize_t brightness_store(struct device *dev, struct device_attribute *attr,
				const char *buf, size_t count)
{
	unsigned long val;
	int ret = kstrtoul(buf, 10, &val);

	if (ret || val > 100)
		return -EINVAL;

	mutex_lock(&omen_rgb_lock);
	current_brightness = (u8)val;
	ret = apply_lighting_locked(true);
	mutex_unlock(&omen_rgb_lock);

	return ret ? ret : count;
}
static DEVICE_ATTR_RW(brightness);

/* Sysfs: trigger diagnostics */
static ssize_t diagnose_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	mutex_lock(&omen_rgb_lock);
	run_lighting_diagnostics_locked();
	mutex_unlock(&omen_rgb_lock);

	return sysfs_emit(buf, "Diagnostics run, check dmesg\n");
}
static DEVICE_ATTR_RO(diagnose);

/* Sysfs: raw_cmd - e.g. "11 00" or "7 FF000064" or "12" */
static ssize_t raw_cmd_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	ssize_t len;

	mutex_lock(&omen_rgb_lock);
	len = sysfs_emit(buf, "%s", raw_last_result);
	mutex_unlock(&omen_rgb_lock);

	return len;
}

static ssize_t raw_cmd_store(struct device *dev, struct device_attribute *attr,
			     const char *buf, size_t count)
{
	int subcmd;
	u8 payload[128];
	int insize = 4, outsize = 4;
	int ret, i = 0;
	const char *hex_str;

	memset(payload, 0, sizeof(payload));

	if (sscanf(buf, "%d", &subcmd) < 1 || subcmd < 0)
		return -EINVAL;

	hex_str = strchr(buf, ' ');
	if (hex_str) {
		size_t hex_len;

		while (*hex_str == ' ')
			hex_str++;

		hex_len = strcspn(hex_str, " \t\r\n");
		for (i = 0; i < (int)(hex_len / 2) && i < (int)sizeof(payload); i++) {
			char byte_str[3] = { hex_str[i * 2], hex_str[i * 2 + 1], '\0' };
			u8 val;

			if (kstrtou8(byte_str, 16, &val))
				return -EINVAL;
			payload[i] = val;
		}
		if (i > 0)
			insize = (i < 4) ? 4 : i;
	}

	/* Subcmd 5 (backlight byte) needs a 4-byte output: with outsize 0 the
	 * WMI method dispatches as void and the firmware ignores the write. */
	if (subcmd == 3 || subcmd == 7 || subcmd == 9) {
		outsize = 0;
		if (insize < 4)
			insize = 128;
	} else if (subcmd == 5) {
		outsize = 4;
		if (insize < 4)
			insize = 4;
	} else if (subcmd == 2 || subcmd == 6 || subcmd == 8) {
		outsize = 128;
		if (insize < outsize)
			insize = outsize;
	} else {
		outsize = 4;
		if (insize < outsize)
			insize = outsize;
	}

	mutex_lock(&omen_rgb_lock);

	pr_info("raw_cmd: Subcmd %d, insize %d, outsize %d, input: %*ph\n",
		subcmd, insize, outsize, min(insize, 16), payload);

	ret = hp_wmi_perform_query(subcmd, HPWMI_FOURZONE, payload, insize, outsize);

	/* Invalidate state cache in case raw_cmd altered EC registers */
	hw_cache_valid = false;

	pr_info("raw_cmd: Subcmd %d ret=%d, output: %*ph\n",
		subcmd, ret, min(outsize, 16), payload);

	snprintf(raw_last_result, sizeof(raw_last_result),
		 "Subcmd %d: ret=%d, data: %*ph\n", subcmd, ret, min(outsize, 16), payload);

	mutex_unlock(&omen_rgb_lock);
	return count;
}
static DEVICE_ATTR_RW(raw_cmd);

static ssize_t mode_status_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	u8 data[4] = {0};
	int ret;

	mutex_lock(&omen_rgb_lock);
	ret = hp_wmi_perform_query(QUERY_MODE_STATUS, HPWMI_FOURZONE, data, 4, 4);
	mutex_unlock(&omen_rgb_lock);

	if (ret)
		return sysfs_emit(buf, "error %d\n", ret);

	return sysfs_emit(buf, "0x%02x (raw: %*ph)\n", data[0], 4, data);
}
static DEVICE_ATTR_RO(mode_status);

static struct attribute *omen_rgb_attrs[] = {
	&dev_attr_zones.attr,
	&dev_attr_all.attr,
	&dev_attr_zone0.attr,
	&dev_attr_zone1.attr,
	&dev_attr_zone2.attr,
	&dev_attr_zone3.attr,
	&dev_attr_wasd.attr,
	&dev_attr_left.attr,
	&dev_attr_center.attr,
	&dev_attr_right.attr,
	&dev_attr_brightness.attr,
	&dev_attr_mode_status.attr,
	&dev_attr_diagnose.attr,
	&dev_attr_raw_cmd.attr,
	NULL
};

static const struct attribute_group omen_rgb_group = {
	.attrs = omen_rgb_attrs,
};

/* Power Management: automatically restore keyboard lighting after system wake */
static int omen_rgb_resume(struct device *dev)
{
	mutex_lock(&omen_rgb_lock);
	hw_cache_valid = false;
	apply_lighting_locked(true);
	mutex_unlock(&omen_rgb_lock);
	return 0;
}

static DEFINE_SIMPLE_DEV_PM_OPS(omen_rgb_pm_ops, NULL, omen_rgb_resume);

static struct platform_driver omen_rgb_driver = {
	.driver = {
		.name = "omen-hyperx-rgb",
		.pm = pm_sleep_ptr(&omen_rgb_pm_ops),
	},
};

static int __init omen_hyperx_rgb_init(void)
{
	int ret, i;
	u8 buf[128];

	if (!wmi_has_guid(HPWMI_BIOS_GUID)) {
		pr_err("WMI BIOS GUID not found!\n");
		return -ENODEV;
	}

	mutex_lock(&omen_rgb_lock);
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(QUERY_COLOR_GET, HPWMI_FOURZONE, buf, 128, 128);
	if (ret == 0 && buf[0] == 0x01 && buf[6] == 0x04) {
		for (i = 0; i < 4; i++) {
			zones[i].r = buf[7 + i * 3 + 0];
			zones[i].g = buf[7 + i * 3 + 1];
			zones[i].b = buf[7 + i * 3 + 2];
		}
		if (buf[3] <= 100)
			current_brightness = buf[3];

		memcpy(hw_zones, zones, sizeof(zones));
		hw_brightness = current_brightness;
		hw_cache_valid = true;
		last_apply_jiffies = jiffies;

		pr_info("Hardware state synced: b=%u, WASD=#%02X%02X%02X, Left=#%02X%02X%02X, Center=#%02X%02X%02X, Right=#%02X%02X%02X\n",
			current_brightness,
			zones[0].r, zones[0].g, zones[0].b,
			zones[1].r, zones[1].g, zones[1].b,
			zones[2].r, zones[2].g, zones[2].b,
			zones[3].r, zones[3].g, zones[3].b);
	}
	mutex_unlock(&omen_rgb_lock);

	ret = platform_driver_register(&omen_rgb_driver);
	if (ret)
		return ret;

	pdev = platform_device_register_simple("omen-hyperx-rgb", PLATFORM_DEVID_NONE, NULL, 0);
	if (IS_ERR(pdev)) {
		ret = PTR_ERR(pdev);
		platform_driver_unregister(&omen_rgb_driver);
		return ret;
	}

	ret = sysfs_create_group(&pdev->dev.kobj, &omen_rgb_group);
	if (ret) {
		platform_device_unregister(pdev);
		platform_driver_unregister(&omen_rgb_driver);
		return ret;
	}

	pr_info("Loaded successfully. Isolated RGB controller active.\n");
	return 0;
}

static void __exit omen_hyperx_rgb_exit(void)
{
	if (pdev) {
		sysfs_remove_group(&pdev->dev.kobj, &omen_rgb_group);
		platform_device_unregister(pdev);
	}
	platform_driver_unregister(&omen_rgb_driver);
	pr_info("Unloaded.\n");
}

module_init(omen_hyperx_rgb_init);
module_exit(omen_hyperx_rgb_exit);