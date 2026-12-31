/* Zeybros ring-3 userspace link layout.
 *
 * Loaded above the kernel's low 1 GiB identity map (the kernel refuses to
 * subdivide that window for user pages) and well below the user stack at
 * 2 GiB. The ELF loader maps every PT_LOAD segment and jumps to _start. */
ENTRY(_start)

SECTIONS
{
    . = 0x40000000;

    .text :
    {
        *(.text._start)
        *(.text .text.*)
    }

    . = ALIGN(4096);

    .rodata :
    {
        *(.rodata .rodata.*)
    }

    . = ALIGN(4096);

    .data :
    {
        *(.data .data.*)
        *(.got .got.plt)
    }

    . = ALIGN(4096);

    .bss :
    {
        *(.bss .bss.*)
        *(COMMON)
    }

    /DISCARD/ :
    {
        *(.eh_frame .eh_frame_hdr)
        *(.comment)
        *(.note .note.*)
        *(.gcc_except_table*)
        *(.rela.*)
    }
}
