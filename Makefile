obj-m := omen_hyperx_rgb.o

KDIR ?= /lib/modules/$(shell uname -r)/build

default:
	$(MAKE) -C $(KDIR) M=$(PWD) CC=clang LLVM=1 modules

cli:
	cargo build --release

install: cli
	sudo install -m 755 target/release/hyperx-rgb /usr/local/bin/hyperx-rgb
	sudo ln -sf /usr/local/bin/hyperx-rgb /usr/local/bin/omen-rgb

clean:
	$(MAKE) -C $(KDIR) M=$(PWD) clean
	cargo clean
