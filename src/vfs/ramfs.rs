use super::Vfs;

pub fn seed(vfs: &mut Vfs) {
    vfs.write_file("/readme.txt", b"Xdos ramfs \xE2\x80\x94 open via syscall open/read.\n".to_vec());
    vfs.write_file("/motd.txt", b"Welcome to userland.\n".to_vec());
}
