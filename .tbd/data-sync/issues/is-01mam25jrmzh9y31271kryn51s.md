---
type: is
id: is-01mam25jrmzh9y31271kryn51s
title: Add the automount VM recipe to linux-host-gate.md
kind: task
status: open
priority: 2
version: 2
labels: []
dependencies: []
created_at: 2026-12-24T12:59:42.228Z
updated_at: 2026-12-24T13:00:13.892Z
---
Cloud hosts lack autofs. The 7 volumes_automount tests run as root in a qemu VM (software emulation, no KVM): Ubuntu 6.8 generic kernel and modules packages, an initramfs from busybox-static with the test binary and its libraries, and init starting the tests under setsid, because autofs refuses process group 0 with EINVAL and the tests then skip. apt: qemu-system-x86 busybox-static cpio zstd kmod. Expect 7 passed and no 'skipped:' line. Do it after Stack #505 and #506 land, so their gated head does not change. Script used: 

#!/bin/bash
# usage: run.sh TEST_BINARY LABEL. Boots Ubuntu 6.8 (has autofs) under qemu TCG and runs volumes_automount as root.
# Needs apt: qemu-system-x86 busybox-static cpio zstd; and in /var/tmp/vm/root the unpacked linux-image + linux-modules debs.
# setsid in init matters: autofs refuses process group 0 with EINVAL and the tests then skip.
set -eu; T=$1; L=$2; cd /var/tmp/vm; cp "$T" ird/bin/automount-tests
ldd "$T" | grep -oE '/[^ ]+' | sort -u | while read l; do mkdir -p "ird$(dirname $l)"; cp -L "$l" "ird$l"; done
(cd ird && find . | cpio -o -H newc --quiet | gzip -1 > ../$L.gz)
timeout 100 qemu-system-x86_64 -accel tcg -cpu max -smp 2 -m 2048 -nographic -no-reboot -net none -kernel root/boot/vmlinuz-* -initrd $L.gz -append "console=ttyS0 quiet panic=-1" > $L.log 2>&1
n=$(grep -c 'skipped:' $L.log || true); tr -d '\r' < $L.log | grep -E "result|EXIT"; echo "skipped: $n"
grep -q "TESTS EXIT 0" $L.log && grep -q "7 passed; 0 failed" $L.log && [ "$n" = 0 ]

## Notes

init used in the VM:
#!/bin/sh
export PATH=/bin HOME=/root TMPDIR=/tmp RUST_BACKTRACE=1
B=/bin/busybox
$B mount -t proc proc /proc; $B mount -t sysfs sysfs /sys; $B mount -t devtmpfs dev /dev; $B mount -t tmpfs tmpfs /tmp
$B mount -t debugfs debugfs /sys/kernel/debug
$B insmod /autofs4.ko; echo "KERNEL $($B uname -r) uid $($B id -u)"; $B grep autofs /proc/filesystems
$B setsid -c /bin/automount-tests --nocapture --test-threads=1 </dev/console >/dev/console 2>&1; echo "TESTS EXIT $?"; $B dmesg | $B grep -i autofs
$B poweroff -f
