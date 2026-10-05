obj-m := omen_hyperx_rgb.o

KDIR ?= /lib/modules/$(shell uname -r)/build

default:
	$(MAKE) -C $(KDIR) M=$(PWD) CC=clang LLVM=1 modules

clean:
	$(MAKE) -C $(KDIR) M=$(PWD) clean
