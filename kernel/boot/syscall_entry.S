# AMD64 SYSCALL entry — numbers must match zeybros/abi/src/syscall.rs
# At entry: rax=num; rdi, rsi, rdx, r10, r8, r9 = args 1..6; rcx=return RIP; r11=RFLAGS.
#
# The syscall instruction does not switch stacks, so the entry sequence
# stashes the user RSP and loads the current task's kernel stack top from
# SYSCALL_KERNEL_STACK_TOP (published by the scheduler before every
# switch, alongside TSS.RSP0). IF is still masked here by SFMASK, so the
# single scratch slot cannot be touched by another context until the
# user RSP has been copied onto this task's own kernel stack.
#
# The saved user RSP lives in this stack frame, not in a global, so a
# syscall that enables interrupts (e.g. Sleep) can be preempted and
# resumed just like any other kernel context. Before returning, IF is
# masked again so restoring the user stack and SYSRET cannot be
# interrupted in ring 0.
#
# Alignment: kernel stack top is 16-byte aligned. The frame is 9 qwords
# (saved user RSP, rcx, r11, r9, r8, r10, rdx, rsi, rdi) = 72 bytes,
# leaving RSP 8 mod 16; the 24-byte outgoing-argument slot (a6 at 0,
# 16 bytes padding) restores 0 mod 16 at the call.

    .global syscall_entry
    .code64
syscall_entry:
    mov     %rsp, SYSCALL_SCRATCH_RSP(%rip)
    mov     SYSCALL_KERNEL_STACK_TOP(%rip), %rsp

    pushq   SYSCALL_SCRATCH_RSP(%rip)  # saved user RSP (restored last)
    push    %rcx                 # user RIP
    push    %r11                 # user RFLAGS
    push    %r9                  # arg 6
    push    %r8                  # arg 5
    push    %r10                 # arg 4
    push    %rdx                 # arg 3
    push    %rsi                 # arg 2
    push    %rdi                 # arg 1

    # Rearrange into the SysV C calling convention used by
    # syscall_dispatch(num, a1, a2, a3, a4, a5, a6):
    #   rdi=num, rsi=a1, rdx=a2, rcx=a3, r8=a4, r9=a5, stack=a6.
    mov     %rax, %rdi           # num
    mov     0(%rsp), %rsi        # a1
    mov     8(%rsp), %rdx        # a2
    mov     16(%rsp), %rcx       # a3
    mov     24(%rsp), %r8        # a4
    mov     32(%rsp), %r9        # a5

    sub     $24, %rsp            # outgoing arg 7 + alignment padding
    mov     64(%rsp), %rax       # saved r9 = a6 (old +40, new +64)
    mov     %rax, 0(%rsp)

    call    syscall_dispatch

    # Mask IF before restoring registers and the user stack: a dispatch
    # such as Sleep may have enabled interrupts while it waited.
    cli
    add     $24, %rsp            # drop a6 slot
    pop     %rdi                 # restore saved argument registers
    pop     %rsi
    pop     %rdx
    pop     %r10
    pop     %r8
    pop     %r9
    pop     %r11                 # user RFLAGS for sysret
    pop     %rcx                 # user RIP for sysret
    mov     (%rsp), %rsp         # restore saved user RSP
    sysretq
