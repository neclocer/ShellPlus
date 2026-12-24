// Отладка импорта сцен Wallpaper Engine: cargo run --example we_dump -- <папка или scene.pkg>
fn main() {
    let arg = std::env::args().nth(1).expect("путь");
    let p = std::path::Path::new(&arg);
    let pkg_path = if p.is_dir() { p.join("scene.pkg") } else { p.to_path_buf() };
    let files = shellplus::we::read_pkg(&std::fs::read(&pkg_path).unwrap()).unwrap();
    let mut names: Vec<_> = files.iter().map(|(k, v)| (k.clone(), v.len())).collect();
    names.sort();
    for (n, l) in &names {
        println!("{l:>10}  {n}");
    }
    for (n, b) in &files {
        if n.ends_with(".tex") {
            match shellplus::we::read_tex(b) {
                Ok(i) => println!("tex ok {n} {}x{}", i.width(), i.height()),
                Err(e) => println!("tex ERR {n}: {e}"),
            }
        }
    }
    if p.is_dir() {
        match shellplus::we::import(&arg) {
            Ok(r) => println!("IMPORT ok: kind={} layers={} path={} skipped={}", r.kind, r.layers, r.path, r.skipped),
            Err(e) => println!("IMPORT ERR: {e}"),
        }
    }
}
// extra: печать файла из архива
#[allow(dead_code)]
fn _x() {}
