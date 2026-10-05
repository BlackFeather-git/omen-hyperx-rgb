obj-m := omen_hyperx_rgb.o

KDIR ?= /lib/modules/$(shell uname -r)/build

default:
	$(MAKE) -C $(KDIR) M=$(PWD) CC=clang LLVM=1 modules

cli:
	cargo build --release

install: cli
	sudo cp target/release/omen-rgb /usr/local/bin/omen-rgb
	sudo chmod 755 /usr/local/bin/omen-rgb

clean:
	$(MAKE) -C $(KDIR) M=$(PWD) clean
	cargo clean
