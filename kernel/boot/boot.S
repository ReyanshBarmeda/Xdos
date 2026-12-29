.intel_syntax noprefix

# ------------------------------------------------------------------
# Xdos boot stub (32-bit)
# Entered by a Multiboot2-compliant loader (e.g. GRUB) in protected
# mode. Verifies the CPU, builds identity-mapped page tables for the
# first 1 GiB, switches on long mode, then far-jumps into the 64-bit
# trampoline (long_mode_start.S) which hands off to Rust.
# ------------------------------------------------------------------

.section .multiboot_header, "a"
header_start:
    .long 0xe85250d6                          # magic
    .long 0                                    # architecture: i386
    .long header_end - header_start            # header length
    .long -(0xe85250d6 + 0 + (header_end - header_start))  # checksum

    # framebuffer tag (type 5) — request linear FB when firmware provides one
    .align 8
    .word 5
    .word 0
    .long 20
    .long 1024
    .long 768
    .long 0

    # Multiboot2 tags must start on an 8-byte boundary; the 20-byte
    # framebuffer tag above leaves us 4 bytes short, so pad before the
    # end tag or GRUB reads the end tag's size field as a tag type.
    .balign 8

    # end tag
    .word 0
    .word 0
    .long 8
header_end:

.section .text
.code32
.global start
.extern long_mode_start

start:
    mov esp, offset stack_top

    # GRUB leaves the Multiboot2 info structure address in ebx. CPUID
    # clobbers ebx, so stash it immediately; long_mode_start.S reloads it
    # and passes it to kernel_main. The high 4 bytes stay zero because
    # the ELF loader zeroes .bss and the pointer is always below 4 GiB.
    mov [multiboot_info_ptr], ebx

    call check_multiboot
    call check_cpuid
    call check_long_mode

    call set_up_page_tables
    call enable_paging

    lgdt [gdt64_pointer]

    # Far jump into the 64-bit code segment. Written in AT&T syntax because
    # Clang's integrated assembler rejects `jmp 0x08:symbol` in Intel syntax.
    .att_syntax prefix
    ljmp $0x08, $long_mode_start
    .intel_syntax noprefix

check_multiboot:
    cmp eax, 0x36d76289
    jne .no_multiboot
    ret
.no_multiboot:
    mov al, '0'
    jmp error

check_cpuid:
    pushfd
    pop eax
    mov ecx, eax
    xor eax, 1 << 21
    push eax
    popfd
    pushfd
    pop eax
    push ecx
    popfd
    cmp eax, ecx
    je .no_cpuid
    ret
.no_cpuid:
    mov al, '1'
    jmp error

check_long_mode:
    mov eax, 0x80000000
    cpuid
    cmp eax, 0x80000001
    jb .no_long_mode

    mov eax, 0x80000001
    cpuid
    test edx, 1 << 29
    jz .no_long_mode
    ret
.no_long_mode:
    mov al, '2'
    jmp error

set_up_page_tables:
    # --- Low identity map (first 1 GiB, supervisor-only) -----------------
    # L4[0] -> low L3
    mov eax, offset page_table_l3
    or eax, 0b11
    mov [page_table_l4], eax

    # L3[0] -> low L2
    mov eax, offset page_table_l2
    or eax, 0b11
    mov [page_table_l3], eax

    # Identity-map the first 1 GiB with 2 MiB pages
    mov ecx, 0
.map_l2_loop:
    mov eax, 0x200000
    mul ecx
    or eax, 0b10000011          # present + writable + huge page
    mov [page_table_l2 + ecx * 8], eax

    inc ecx
    cmp ecx, 512
    jne .map_l2_loop

    # --- Higher-half direct physical map (64 GiB at 0xFFFF_8000_0000_0000)
    # L4[256] -> physical-map L3
    mov eax, offset page_table_phys_l3
    or eax, 0b11
    mov [page_table_l4 + 256 * 8], eax

    # 64 L3 entries, each covering 1 GiB with 512 2 MiB pages.
    # Entries are written as two 32-bit halves because this runs before
    # long mode; physical addresses >= 4 GiB put bits in the high dword.
    xor ecx, ecx                # gi = 0..63
.phys_l3_loop:
    mov eax, ecx
    shl eax, 12                 # gi * 4096
    add eax, offset page_table_phys_l2
    mov esi, eax                # esi -> this GiB's L2 table
    or eax, 0b11
    mov [page_table_phys_l3 + ecx * 8], eax

    xor edx, edx                # j = 0..511
    mov edi, ecx
    and edi, 3
    shl edi, 30                 # low 32 bits of gi * 1 GiB
.phys_l2_loop:
    mov eax, edx
    shl eax, 21                 # j * 2 MiB
    or eax, edi
    or eax, 0b10000011          # present + writable + huge page
    mov [esi + edx * 8], eax
    mov eax, ecx
    shr eax, 2                  # high 32 bits of gi * 1 GiB
    or eax, 0x80000000          # NX: direct map is data-only
    mov [esi + edx * 8 + 4], eax

    inc edx
    cmp edx, 512
    jne .phys_l2_loop

    inc ecx
    cmp ecx, 64
    jne .phys_l3_loop

    ret

enable_paging:
    mov eax, offset page_table_l4
    mov cr3, eax

    mov eax, cr4
    or eax, 1 << 5               # PAE
    mov cr4, eax

    mov ecx, 0xC0000080          # EFER MSR
    rdmsr
    or eax, 1 << 8               # LME: long mode enable
    or eax, 1 << 11              # NXE: allow the no-execute bit (63) in
                                 # page table entries. Without this, any
                                 # entry with bit 63 set is treated as
                                 # having a reserved bit and faults.
    wrmsr

    mov eax, cr0
    or eax, 1 << 31              # paging
    mov cr0, eax

    ret

# al holds an ASCII error code; prints "ERR: <code>" in red on white in
# VGA text memory and a descriptive message on COM1, then halts.
#
# The VGA text write is invisible whenever GRUB has already switched the
# display to a linear framebuffer (which it does before starting a
# Multiboot2 kernel that requests one), so a boot failure would otherwise
# look like a black screen. The serial line works regardless of the
# display mode and is the primary diagnostic here.
error:
    mov bl, al
    mov dword ptr [0xb8000], 0x4f524f45
    mov dword ptr [0xb8004], 0x4f3a4f52
    mov dword ptr [0xb8008], 0x4f204f20
    mov byte ptr  [0xb800a], bl

    call serial_init
    mov esi, offset msg_err_prefix
    call serial_puts
    mov al, bl
    call serial_putc
    cmp bl, '0'
    je .err_no_multiboot
    cmp bl, '1'
    je .err_no_cpuid
    cmp bl, '2'
    je .err_no_long_mode
    mov esi, offset msg_err_unknown
    jmp .print_detail
.err_no_multiboot:
    mov esi, offset msg_err_no_multiboot
    jmp .print_detail
.err_no_cpuid:
    mov esi, offset msg_err_no_cpuid
    jmp .print_detail
.err_no_long_mode:
    mov esi, offset msg_err_no_long_mode
.print_detail:
    call serial_puts
.hang:
    cli
    hlt
    jmp .hang

# Set up COM1 (0x3F8) for polled 115200 8N1 output.
serial_init:
    mov dx, 0x3F9
    xor al, al
    out dx, al                  # disable UART interrupts
    mov dx, 0x3FB
    mov al, 0x80
    out dx, al                  # DLAB on
    mov dx, 0x3F8
    mov al, 1
    out dx, al                  # divisor low = 1 (115200 baud)
    mov dx, 0x3F9
    xor al, al
    out dx, al                  # divisor high = 0
    mov dx, 0x3FB
    mov al, 0x03
    out dx, al                  # 8 data bits, no parity, one stop bit
    mov dx, 0x3FA
    mov al, 0xC7
    out dx, al                  # enable and clear FIFOs
    mov dx, 0x3FC
    mov al, 0x0B
    out dx, al                  # DTR + RTS + OUT2
    ret

# al = byte to transmit
serial_putc:
    push dx
    push ax
    mov ah, al
    mov dx, 0x3FD
.wait:
    in al, dx
    test al, 0x20               # THR empty?
    jz .wait
    mov dx, 0x3F8
    mov al, ah
    out dx, al
    pop ax
    pop dx
    ret

# esi = NUL-terminated string in the low identity map
serial_puts:
    push eax
.next:
    mov al, [esi]
    test al, al
    jz .done
    call serial_putc
    inc esi
    jmp .next
.done:
    pop eax
    ret

.section .bss
.balign 4096
page_table_l4:
    .skip 4096
page_table_l3:
    .skip 4096
page_table_l2:
    .skip 4096
# Higher-half physical map: one PDPT plus 64 L2 tables (64 GiB of 2 MiB
# pages at 0xFFFF_8000_0000_0000).
page_table_phys_l3:
    .skip 4096
page_table_phys_l2:
    .skip 4096 * 64
stack_bottom:
    .skip 4096 * 4
stack_top:

.global multiboot_info_ptr
multiboot_info_ptr:
    .skip 8

.section .rodata
.balign 8
gdt64:
    .quad 0                                            # null descriptor
gdt64_code:
    .quad (1<<43) | (1<<44) | (1<<47) | (1<<53)         # exec, code/data, present, long-mode
gdt64_end:
gdt64_pointer:
    .word gdt64_end - gdt64 - 1
    .quad gdt64

# Boot-stub diagnostic messages (plain ASCII, printed on COM1).
msg_err_prefix:
    .asciz "\r\nXDOS-BOOT-ERROR: code "
msg_err_no_multiboot:
    .asciz " - Multiboot2 boot magic missing; boot the ISO with GRUB 'multiboot2'\r\n"
msg_err_no_cpuid:
    .asciz " - CPUID is not supported; Xdos needs an x86_64 CPU\r\n"
msg_err_no_long_mode:
    .asciz " - CPU Long Mode (x86_64) not available. In VirtualBox create a 64-bit VM (ostype Other_64) and run: VBoxManage modifyvm <vm> --x86-pae=on --x86-long-mode=on\r\n"
msg_err_unknown:
    .asciz " - unknown boot error\r\n"
