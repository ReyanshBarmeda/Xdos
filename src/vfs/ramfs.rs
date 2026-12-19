use super::Vfs;

pub fn seed(vfs: &mut Vfs) {
    vfs.write_file(
        "/readme.txt",
        b"Welcome to Xdos!\n\nXdos is a small x86_64 hobby operating system written in Rust (no_std).\n\nIncluded apps: Terminal, Files, Notepad, Calculator, About.\nIncluded games: Snake, Pong, Tic-Tac-Toe, 2048.\n\nUse the Xdos menu in the top bar or click a desktop icon to launch an app.\n".to_vec(),
    );
    vfs.write_file(
        "/motd.txt",
        b"Xdos 0.2.1\nHave fun exploring the desktop.\n".to_vec(),
    );
    vfs.write_file(
        "/notes.txt",
        b"Shopping list\n- more RAM\n- faster pixels\n- one more game of snake\n".to_vec(),
    );
}
