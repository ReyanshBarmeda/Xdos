# AMD64 SYSCALL entry — must match userland/abi/syscall_numbers.json
# At entry: rax=num; rdi, rsi, rdx, r10, r8, r9 = args 1..6; rcx=return RIP; r11=RFLAGS.
#
# The syscall instruction does not switch stacks, so this handler runs on
# the user stack. IF is masked by SFMASK on entry, so no interrupt can
# preempt us there. All argument registers are restored before SYSRET,
# keeping the kernel's register clobbers invisible to user code (the
# Win64 API thunks rely on rdi/rsi being preserved).

    .global syscall_entry
    .code64
syscall_entry:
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
    push    40(%rsp)             # a6 (slot still holds saved r9)

    call    syscall_dispatch

    add     $8, %rsp             # drop a6
    pop     %rdi                 # restore saved argument registers
    pop     %rsi
    pop     %rdx
    pop     %r10
    pop     %r8
    pop     %r9
    pop     %r11                 # user RFLAGS for sysret
    pop     %rcx                 # user RIP for sysret
    sysretq
