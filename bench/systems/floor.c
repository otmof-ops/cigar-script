// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// floor: a program that does nothing, with no C library. What `launch` reports for it is what the launcher
// itself adds to every reading: the time of a fork, an exec and a wait, and the memory a child starts with.
void _start(void) {
    __asm__ volatile("mov $60, %eax\n"
                     "xor %edi, %edi\n"
                     "syscall");
}
