// SPDX-License-Identifier: GPL-2.0
/*
 * OMEN HyperX Clean RGB Lighting Controller
 * Designed specifically for HP HyperX OMEN 15-ga0xxx (Board 8EDC)
 *
 * Ground-up rewrite by Raven & Assistant.
 * ZERO fan interference, ZERO thermal registers, PURE lighting.
 */

#define pr_fmt(fmt) "omen_hyperx_rgb: " fmt

#include <linux/module.h>
#include <linux/init.h>
#include <linux/kernel.h>
#include <linux/wmi.h>
#include <linux/platform_device.h>
#include <linux/string.h>
#include <linux/slab.h>

MODULE_AUTHOR("Raven & Assistant");
MODULE_DESCRIPTION("Surgical RGB Controller for HP HyperX OMEN");
MODULE_LICENSE("GPL");

#define HPWMI_BIOS_GUID "5FB7F034-2C63-45E9-BE91-3D44E2C707E4"
#define HPWMI_FOURZONE  0x020009

enum hp_wmi_query {
	QUERY_GET_PLATFORM_INFO = 1,
	QUERY_COLOR_GET        = 2,
	QUERY_COLOR_SET        = 3,
	QUERY_STATUS           = 4,
	QUERY_SET_BRIGHTNESS   = 5,
};

struct bios_args {
	u32 signature;
	u32 command;
	u32 commandtype;
	u32 datasize;
	u8 data[128];
};

struct bios_return {
	u32 sigpass;
	u32 return_code;
};

struct rgb_color {
	u8 r;
	u8 g;
	u8 b;
};

static struct rgb_color zones[4] = {
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00},
	{0xFF, 0x00, 0x00}
};

static u8 current_brightness = 100;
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

static int hp_wmi_perform_query(int query, u32 command, void *buffer, int insize, int outsize)
{
	int mid;
	struct bios_return *bios_return;
	int actual_outsize;
	union acpi_object *obj;
	struct bios_args args = {
		.signature = 0x55434553, /* "SECU" */
		.command = command,
		.commandtype = query,
		.datasize = insize,
		.data = {0},
	};
	struct acpi_buffer input = {sizeof(struct bios_args), &args};
	struct acpi_buffer output = {ACPI_ALLOCATE_BUFFER, NULL};
	int ret = 0;

	mid = encode_outsize_for_pvsz(outsize);
	if (mid < 0)
		return mid;
	if (insize > sizeof(args.data))
		return -EINVAL;
	if (insize > 0 && buffer)
		memcpy(&args.data[0], buffer, insize);

	ret = wmi_evaluate_method(HPWMI_BIOS_GUID, 0, mid, &input, &output);
	if (ret) {
		pr_err("wmi_evaluate_method query %d failed: %d\n", query, ret);
		return ret;
	}

	obj = output.pointer;
	if (!obj)
		return -EINVAL;

	if (obj->type != ACPI_TYPE_BUFFER) {
		pr_warn("Query %d returned non-buffer obj type %d\n", query, obj->type);
		ret = -EINVAL;
		goto out_free;
	}

	if (obj->buffer.length < sizeof(*bios_return)) {
		pr_warn("Query %d returned short buffer (%u < %zu)\n",
			query, obj->buffer.length, sizeof(*bios_return));
		ret = -EINVAL;
		goto out_free;
	}

	bios_return = (struct bios_return *)obj->buffer.pointer;
	ret = bios_return->return_code;
	if (ret) {
		pr_warn("Query %d returned error code 0x%x\n", query, ret);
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

static void run_lighting_diagnostics(void)
{
	u8 buf[128];
	int ret;

	pr_info("=== STARTING LIGHTING HARDWARE DIAGNOSTICS ===\n");

	/* 1. Query 1: Platform Info (4 bytes) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(1, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 1 (Info) ret=%d, data: %*ph\n", ret, 4, buf);

	/* 2. Query 4: Status (4 bytes) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(4, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 4 (Status) ret=%d, data: %*ph\n", ret, 4, buf);

	/* 3. Query 2: Current Colors from EC (128 bytes) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(2, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 2 (Colors 0..39) ret=%d, data: %*ph\n", ret, 40, buf);

	/* 4. Query 6 (128 bytes out) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(6, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 6 ret=%d, bytes 0..39: %*ph\n", ret, 40, buf);
	pr_info("DIAG: Subcmd 6 bytes 40..79: %*ph\n", 40, buf + 40);

	/* 5. Query 8 (128 bytes out) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(8, HPWMI_FOURZONE, buf, 128, 128);
	pr_info("DIAG: Subcmd 8 ret=%d, bytes 0..39: %*ph\n", ret, 40, buf);

	/* 6. Query 10 (0x0A, 1 byte out) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(10, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 10 ret=%d, data: %*ph\n", ret, 4, buf);

	/* 7. Query 11 (0x0B, 1 byte out) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(11, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 11 ret=%d, data: %*ph\n", ret, 4, buf);

	/* 8. Query 12 (0x0C, 4 bytes out) */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(12, HPWMI_FOURZONE, buf, 4, 4);
	pr_info("DIAG: Subcmd 12 ret=%d, data: %*ph\n", ret, 4, buf);


	pr_info("=== DIAGNOSTICS COMPLETE ===\n");
}

static int apply_lighting(void)
{
	u8 packet[128];
	int i, ret;

	memset(packet, 0, sizeof(packet));
	packet[0] = 0x01;  /* Target: 1 = Four-Zone Keyboard */
	packet[1] = 0x00;  /* Effect: 0 = Static */
	packet[2] = 0x00;  /* Options */
	packet[3] = (current_brightness > 100) ? 100 : current_brightness; /* Brightness 0..100 */
	packet[4] = 0x00;
	packet[5] = 0x00;
	packet[6] = 0x04;  /* Zone Count: 4 */

	for (i = 0; i < 4; i++) {
		int pos = 7 + (i * 3);
		packet[pos + 0] = zones[i].r;
		packet[pos + 1] = zones[i].g;
		packet[pos + 2] = zones[i].b;
	}

	/* Quiet apply for high framerate animations: no syslog spam */
	ret = hp_wmi_perform_query(11, HPWMI_FOURZONE, packet, 128, 4);
	return ret;
}

/* Parse 6-char hex RRGGBB */
static int parse_hex_color(const char *buf, struct rgb_color *col)
{
	unsigned long val;
	int ret;

	while (*buf == '#' || *buf == ' ')
		buf++;

	ret = kstrtoul(buf, 16, &val);
	if (ret)
		return ret;
	if (val > 0xFFFFFF)
		return -EINVAL;

	col->r = (val >> 16) & 0xFF;
	col->g = (val >> 8) & 0xFF;
	col->b = val & 0xFF;
	return 0;
}

/* Sysfs: zones - atomic 4-zone write "RRGGBB RRGGBB RRGGBB RRGGBB" in 1 single WMI call */
static ssize_t zones_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return sprintf(buf, "#%02X%02X%02X #%02X%02X%02X #%02X%02X%02X #%02X%02X%02X\n",
		       zones[0].r, zones[0].g, zones[0].b,
		       zones[1].r, zones[1].g, zones[1].b,
		       zones[2].r, zones[2].g, zones[2].b,
		       zones[3].r, zones[3].g, zones[3].b);
}

static ssize_t zones_store(struct device *dev, struct device_attribute *attr, const char *buf, size_t count)
{
	char h0[16], h1[16], h2[16], h3[16];
	struct rgb_color c0, c1, c2, c3;

	if (sscanf(buf, "%15s %15s %15s %15s", h0, h1, h2, h3) != 4)
		return -EINVAL;

	if (parse_hex_color(h0, &c0) || parse_hex_color(h1, &c1) ||
	    parse_hex_color(h2, &c2) || parse_hex_color(h3, &c3))
		return -EINVAL;

	zones[0] = c0;
	zones[1] = c1;
	zones[2] = c2;
	zones[3] = c3;

	apply_lighting();
	return count;
}
static DEVICE_ATTR_RW(zones);

/* Sysfs: all */
static ssize_t all_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return sprintf(buf, "#%02X%02X%02X\n", zones[0].r, zones[0].g, zones[0].b);
}

static ssize_t all_store(struct device *dev, struct device_attribute *attr, const char *buf, size_t count)
{
	struct rgb_color col;
	int ret = parse_hex_color(buf, &col);
	if (ret)
		return ret;

	zones[0] = col;
	zones[1] = col;
	zones[2] = col;
	zones[3] = col;

	apply_lighting();
	return count;
}
static DEVICE_ATTR_RW(all);

/* Sysfs: individual zones */
#define ZONE_ATTR_RW(num) \
static ssize_t zone##num##_show(struct device *dev, struct device_attribute *attr, char *buf) \
{ \
	return sprintf(buf, "#%02X%02X%02X\n", zones[num].r, zones[num].g, zones[num].b); \
} \
static ssize_t zone##num##_store(struct device *dev, struct device_attribute *attr, const char *buf, size_t count) \
{ \
	struct rgb_color col; \
	int ret = parse_hex_color(buf, &col); \
	if (ret) \
		return ret; \
	zones[num] = col; \
	apply_lighting(); \
	return count; \
} \
static DEVICE_ATTR_RW(zone##num);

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
	return sprintf(buf, "%u\n", current_brightness);
}

static ssize_t brightness_store(struct device *dev, struct device_attribute *attr, const char *buf, size_t count)
{
	unsigned long val;
	int ret = kstrtoul(buf, 10, &val);
	if (ret || val > 100)
		return -EINVAL;

	current_brightness = (u8)val;
	apply_lighting();
	return count;
}
static DEVICE_ATTR_RW(brightness);



/* Sysfs: trigger diagnostics */
static ssize_t diagnose_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	run_lighting_diagnostics();
	return sprintf(buf, "Diagnostics run, check dmesg\n");
}
static DEVICE_ATTR_RO(diagnose);

/* Sysfs: raw_cmd - e.g. "11 00" or "7 FF000064" or "12" */
static char raw_last_result[256] = "none\n";

static ssize_t raw_cmd_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	return sprintf(buf, "%s", raw_last_result);
}

static ssize_t raw_cmd_store(struct device *dev, struct device_attribute *attr, const char *buf, size_t count)
{
	int subcmd;
	u8 payload[128];
	int insize = 4, outsize = 4;
	int ret, i;
	char *hex_str;

	memset(payload, 0, sizeof(payload));

	if (sscanf(buf, "%d", &subcmd) < 1)
		return -EINVAL;

	/* Find space and start of hex string if present */
	hex_str = strchr(buf, ' ');
	if (hex_str) {
		int hex_len;
		while (*hex_str == ' ')
			hex_str++;
		hex_len = strlen(hex_str);
		if (hex_str[hex_len - 1] == '\n')
			hex_len--;
		for (i = 0; i < hex_len / 2 && i < 128; i++) {
			char byte_str[3] = { hex_str[i * 2], hex_str[i * 2 + 1], '\0' };
			unsigned long val;
			if (!kstrtoul(byte_str, 16, &val))
				payload[i] = (u8)val;
		}
		if (i > 0)
			insize = (i < 4) ? 4 : i;
	}

	if (subcmd == 3 || subcmd == 5 || subcmd == 7 || subcmd == 9) {
		outsize = 0;
		if (insize < 4)
			insize = (subcmd == 3 || subcmd == 7 || subcmd == 9) ? 128 : 4;
	} else if (subcmd == 2 || subcmd == 6 || subcmd == 8) {
		outsize = 128;
		if (insize < outsize)
			insize = outsize;
	} else {
		outsize = 4;
		if (insize < outsize)
			insize = outsize;
	}

	pr_info("raw_cmd: Subcmd %d, insize %d, outsize %d, input: %*ph\n",
		subcmd, insize, outsize, min(insize, 16), payload);

	ret = hp_wmi_perform_query(subcmd, HPWMI_FOURZONE, payload, insize, outsize);

	pr_info("raw_cmd: Subcmd %d ret=%d, output: %*ph\n",
		subcmd, ret, min(outsize, 16), payload);

	snprintf(raw_last_result, sizeof(raw_last_result),
		 "Subcmd %d: ret=%d, data: %*ph\n", subcmd, ret, min(outsize, 16), payload);

	return count;
}
static DEVICE_ATTR_RW(raw_cmd);

static ssize_t mode_status_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	u8 data[4] = {0};
	int ret = hp_wmi_perform_query(12, HPWMI_FOURZONE, data, 4, 4);
	if (ret)
		return sprintf(buf, "error %d\n", ret);

	return sprintf(buf, "0x%02x (raw: %*ph)\n", data[0], 4, data);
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

static int __init omen_hyperx_rgb_init(void)
{
	int ret, i;
	u8 buf[128];

	if (!wmi_has_guid(HPWMI_BIOS_GUID)) {
		pr_err("WMI BIOS GUID not found!\n");
		return -ENODEV;
	}

	/* Read active hardware color state if present */
	memset(buf, 0, sizeof(buf));
	ret = hp_wmi_perform_query(2, HPWMI_FOURZONE, buf, 128, 128);
	if (ret == 0 && buf[0] == 0x01 && buf[6] == 0x04) {
		for (i = 0; i < 4; i++) {
			zones[i].r = buf[7 + i * 3 + 0];
			zones[i].g = buf[7 + i * 3 + 1];
			zones[i].b = buf[7 + i * 3 + 2];
		}
		if (buf[3] <= 100)
			current_brightness = buf[3];
		pr_info("Hardware state synced: b=%u, WASD=#%02X%02X%02X, Left=#%02X%02X%02X, Center=#%02X%02X%02X, Right=#%02X%02X%02X\n",
			current_brightness,
			zones[0].r, zones[0].g, zones[0].b,
			zones[1].r, zones[1].g, zones[1].b,
			zones[2].r, zones[2].g, zones[2].b,
			zones[3].r, zones[3].g, zones[3].b);
	}

	pdev = platform_device_register_simple("omen-hyperx-rgb", -1, NULL, 0);
	if (IS_ERR(pdev))
		return PTR_ERR(pdev);

	ret = sysfs_create_group(&pdev->dev.kobj, &omen_rgb_group);
	if (ret) {
		platform_device_unregister(pdev);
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
	pr_info("Unloaded.\n");
}

module_init(omen_hyperx_rgb_init);
module_exit(omen_hyperx_rgb_exit);
