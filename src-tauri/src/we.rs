//! Импорт обоев Wallpaper Engine (экспериментально).
//!
//! Видео- и веб-обои просто указывают на свой файл. Сцену (`scene.pkg`) распаковываем:
//! архив PKG → файлы, текстуры TEX → PNG, а `scene.json` с моделями и материалами
//! сводим к простому описанию слоёв (`scene.shellplus.json`), которое рисует окно обоев.
//! Поддерживаются слои-картинки, параллакс от мыши, простые частицы и свойства из project.json.
//! Эффекты-шейдеры, текст со скриптами, «марионеточная» анимация и звуки пропускаются
//! и честно пересчитываются в `skipped`.
//!
//! Форматы PKG и TEX описаны по открытым описаниям сообщества (RePKG, linux-wallpaperengine);
//! код написан с нуля.

use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize)]
pub struct ImportResult {
    /// video | html | scene
    pub kind: String,
    pub title: String,
    /// Файл видео/страницы или папка распакованной сцены.
    pub path: String,
    pub properties: Value,
    /// Что пропущено при упрощении сцены (только для сцен).
    pub skipped: Value,
    pub layers: usize,
}

// ---------------- PKG ----------------

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Reader { b, p: 0 }
    }
    fn i32(&mut self) -> Result<i32, String> {
        let s = self.b.get(self.p..self.p + 4).ok_or("файл обрывается")?;
        self.p += 4;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.p..self.p + n).ok_or("файл обрывается")?;
        self.p += n;
        Ok(s)
    }
    /// Строка с длиной (int32) впереди.
    fn str_i32(&mut self) -> Result<String, String> {
        let n = self.i32()?;
        if !(0..=4096).contains(&n) {
            return Err(format!("странная длина строки {n}"));
        }
        Ok(String::from_utf8_lossy(self.bytes(n as usize)?).into_owned())
    }
    /// Строка до нулевого байта (не длиннее max).
    fn str_nul(&mut self, max: usize) -> Result<String, String> {
        let start = self.p;
        while self.p < self.b.len() && self.p - start < max {
            if self.b[self.p] == 0 {
                let s = String::from_utf8_lossy(&self.b[start..self.p]).into_owned();
                self.p += 1;
                return Ok(s);
            }
            self.p += 1;
        }
        Err("строка без конца".into())
    }
}

/// Читает архив PKG: имя файла → содержимое.
pub fn read_pkg(data: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut r = Reader::new(data);
    let magic = r.str_i32()?;
    if !magic.starts_with("PKGV") {
        return Err(format!("это не архив Wallpaper Engine ({magic})"));
    }
    let count = r.i32()?;
    if !(0..=100_000).contains(&count) {
        return Err("неверное число файлов в архиве".into());
    }
    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name = r.str_i32()?;
        let off = r.i32()? as usize;
        let len = r.i32()? as usize;
        entries.push((name, off, len));
    }
    let base = r.p;
    let mut out = HashMap::new();
    for (name, off, len) in entries {
        let s = data.get(base + off..base + off + len).ok_or_else(|| format!("файл {name} выходит за конец архива"))?;
        out.insert(name.replace('\\', "/"), s.to_vec());
    }
    Ok(out)
}

// ---------------- TEX ----------------

/// Читает текстуру TEX и возвращает первую картинку (первый кадр, верхний мип) в RGBA.
pub fn read_tex(data: &[u8]) -> Result<image::RgbaImage, String> {
    read_tex_opts(data, false)
}

/// `rg_as_flow`: двухканальную текстуру читать как карту направлений (R, G), а не как яркость с прозрачностью.
pub fn read_tex_opts(data: &[u8], rg_as_flow: bool) -> Result<image::RgbaImage, String> {
    let mut r = Reader::new(data);
    let m1 = r.str_nul(16)?;
    let m2 = r.str_nul(16)?;
    if !m1.starts_with("TEXV") || !m2.starts_with("TEXI") {
        return Err("это не текстура Wallpaper Engine".into());
    }
    let format = r.i32()?;
    let _flags = r.i32()?;
    let _tex_w = r.i32()?;
    let _tex_h = r.i32()?;
    let img_w = r.i32()?.max(1) as u32;
    let img_h = r.i32()?.max(1) as u32;
    let _unk = r.i32()?;
    let cont = r.str_nul(16)?;
    let ver: u32 = cont.trim_start_matches("TEXB").parse().map_err(|_| format!("неизвестный контейнер {cont}"))?;
    let images = r.i32()?;
    if images < 1 {
        return Err("в текстуре нет картинок".into());
    }
    let mut fif = -1;
    if ver >= 3 {
        fif = r.i32()?;
    }
    if ver >= 4 {
        let _is_mp4 = r.i32()?;
    }
    let mips = r.i32()?;
    if mips < 1 {
        return Err("в текстуре нет мипмапов".into());
    }
    // Берём первый (самый большой) мипмап первой картинки. В TEXB0004 мип устроен так же, как в TEXB0003.
    let w = r.i32()?.max(1) as u32;
    let h = r.i32()?.max(1) as u32;
    let (lz4, dec_size) = if ver >= 2 { (r.i32()? == 1, r.i32()? as usize) } else { (false, 0) };
    let n = r.i32()?;
    if n < 0 {
        return Err("неверный размер данных".into());
    }
    let raw = r.bytes(n as usize)?;
    let bytes: Vec<u8> = if lz4 {
        lz4_flex::block::decompress(raw, dec_size).map_err(|e| format!("LZ4: {e}"))?
    } else {
        raw.to_vec()
    };
    let full = if fif != -1 {
        image::load_from_memory(&bytes).map_err(|e| format!("картинка внутри текстуры: {e}"))?.to_rgba8()
    } else {
        decode_raw(format, w, h, &bytes, rg_as_flow)?
    };
    // Текстура может быть дополнена до степени двойки — обрезаем до настоящего размера.
    let (cw, ch) = (img_w.min(full.width()), img_h.min(full.height()));
    if cw == full.width() && ch == full.height() {
        Ok(full)
    } else {
        Ok(image::imageops::crop_imm(&full, 0, 0, cw, ch).to_image())
    }
}

fn decode_raw(format: i32, w: u32, h: u32, b: &[u8], rg_as_flow: bool) -> Result<image::RgbaImage, String> {
    let px = (w * h) as usize;
    let out: Vec<u8> = match format {
        0 => b.get(..px * 4).ok_or("мало данных RGBA")?.to_vec(),
        8 => {
            let s = b.get(..px * 2).ok_or("мало данных RG")?;
            if rg_as_flow {
                s.chunks(2).flat_map(|c| [c[0], c[1], 0, 255]).collect()
            } else {
                s.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect()
            }
        }
        9 => {
            let s = b.get(..px).ok_or("мало данных R")?;
            s.iter().flat_map(|&v| [v, v, v, 255]).collect()
        }
        7 => decode_bc(w, h, b, 8, |blk, out| bc1(blk, out, true))?,
        6 => decode_bc(w, h, b, 16, bc2)?,
        4 => decode_bc(w, h, b, 16, bc3)?,
        f => return Err(format!("неизвестный формат текстуры {f}")),
    };
    image::RgbaImage::from_raw(w, h, out).ok_or_else(|| "размер не сходится".into())
}

fn decode_bc(w: u32, h: u32, b: &[u8], block: usize, f: impl Fn(&[u8], &mut [[u8; 4]; 16])) -> Result<Vec<u8>, String> {
    let bw = w.div_ceil(4) as usize;
    let bh = h.div_ceil(4) as usize;
    if b.len() < bw * bh * block {
        return Err("мало данных DXT".into());
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    for by in 0..bh {
        for bx in 0..bw {
            let i = (by * bw + bx) * block;
            let mut px = [[0u8; 4]; 16];
            f(&b[i..i + block], &mut px);
            for (k, p) in px.iter().enumerate() {
                let x = bx * 4 + k % 4;
                let y = by * 4 + k / 4;
                if x < w as usize && y < h as usize {
                    let o = (y * w as usize + x) * 4;
                    out[o..o + 4].copy_from_slice(p);
                }
            }
        }
    }
    Ok(out)
}

fn rgb565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 31) as u32;
    let g = ((c >> 5) & 63) as u32;
    let b = (c & 31) as u32;
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

fn bc1(b: &[u8], out: &mut [[u8; 4]; 16], alpha_mode: bool) {
    let c0 = u16::from_le_bytes([b[0], b[1]]);
    let c1 = u16::from_le_bytes([b[2], b[3]]);
    let (a, bb) = (rgb565(c0), rgb565(c1));
    let mix = |x: u8, y: u8, wx: u32, wy: u32| ((x as u32 * wx + y as u32 * wy) / (wx + wy)) as u8;
    let mut pal = [[a[0], a[1], a[2], 255], [bb[0], bb[1], bb[2], 255], [0; 4], [0; 4]];
    if c0 > c1 || !alpha_mode {
        pal[2] = [mix(a[0], bb[0], 2, 1), mix(a[1], bb[1], 2, 1), mix(a[2], bb[2], 2, 1), 255];
        pal[3] = [mix(a[0], bb[0], 1, 2), mix(a[1], bb[1], 1, 2), mix(a[2], bb[2], 1, 2), 255];
    } else {
        pal[2] = [mix(a[0], bb[0], 1, 1), mix(a[1], bb[1], 1, 1), mix(a[2], bb[2], 1, 1), 255];
        pal[3] = [0, 0, 0, 0];
    }
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    for (i, p) in out.iter_mut().enumerate() {
        *p = pal[((bits >> (i * 2)) & 3) as usize];
    }
}

fn bc2(b: &[u8], out: &mut [[u8; 4]; 16]) {
    bc1(&b[8..16], out, false);
    let a = u64::from_le_bytes(b[0..8].try_into().unwrap());
    for (i, p) in out.iter_mut().enumerate() {
        p[3] = (((a >> (i * 4)) & 15) as u8) * 17;
    }
}

fn bc3(b: &[u8], out: &mut [[u8; 4]; 16]) {
    bc1(&b[8..16], out, false);
    let (a0, a1) = (b[0] as u32, b[1] as u32);
    let mut pal = [a0, a1, 0, 0, 0, 0, 0, 0];
    if a0 > a1 {
        for i in 1..7 {
            pal[i + 1] = ((7 - i as u32) * a0 + i as u32 * a1) / 7;
        }
    } else {
        for i in 1..5 {
            pal[i + 1] = ((5 - i as u32) * a0 + i as u32 * a1) / 5;
        }
        pal[6] = 0;
        pal[7] = 255;
    }
    let mut bits = 0u64;
    for (i, v) in b[2..8].iter().enumerate() {
        bits |= (*v as u64) << (8 * i);
    }
    for (i, p) in out.iter_mut().enumerate() {
        p[3] = pal[((bits >> (i * 3)) & 7) as usize] as u8;
    }
}

// ---------------- Сцена ----------------

/// Значение может быть обёрнуто: {"user": ..., "value": ...}.
fn val(v: &Value) -> &Value {
    match v {
        Value::Object(m) if m.contains_key("value") => &m["value"],
        _ => v,
    }
}

fn nums(v: &Value) -> Vec<f64> {
    match val(v) {
        Value::String(s) => s.split_whitespace().filter_map(|x| x.parse().ok()).collect(),
        Value::Number(n) => vec![n.as_f64().unwrap_or(0.0)],
        Value::Array(a) => a.iter().filter_map(|x| x.as_f64()).collect(),
        _ => vec![],
    }
}

fn num(v: Option<&Value>, def: f64) -> f64 {
    v.map(nums).and_then(|n| n.first().copied()).unwrap_or(def)
}

fn vec2(v: Option<&Value>, def: [f64; 2]) -> [f64; 2] {
    let n = v.map(nums).unwrap_or_default();
    [n.first().copied().unwrap_or(def[0]), n.get(1).copied().unwrap_or(def[1])]
}

/// Видимость слоя: true/false или привязка к свойству из project.json.
fn visibility(v: Option<&Value>) -> Value {
    let Some(v) = v else { return json!(true) };
    match v {
        Value::Bool(b) => json!(b),
        Value::Object(m) => {
            let def = m.get("value").and_then(|x| x.as_bool()).unwrap_or(true);
            match m.get("user") {
                Some(Value::String(p)) => json!({"prop": p, "default": def}),
                Some(Value::Object(u)) => json!({
                    "prop": u.get("name").and_then(|x| x.as_str()).unwrap_or(""),
                    "eq": u.get("condition").map(|c| match c { Value::String(s) => s.clone(), other => other.to_string() }),
                    "default": def
                }),
                _ => json!(def),
            }
        }
        _ => json!(true),
    }
}

/// Источник файлов сцены: архив или распакованная папка.
struct Files {
    pkg: HashMap<String, Vec<u8>>,
    dir: PathBuf,
}

impl Files {
    fn get(&self, name: &str) -> Option<Vec<u8>> {
        let n = name.replace('\\', "/");
        self.pkg.get(&n).cloned().or_else(|| std::fs::read(self.dir.join(&n)).ok())
    }
    fn json(&self, name: &str) -> Option<Value> {
        serde_json::from_slice(&self.get(name)?).ok()
    }
}

fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

struct Builder<'a> {
    files: &'a Files,
    out: &'a Path,
    textures: HashMap<String, Option<(String, u32, u32)>>,
    skipped: Map<String, Value>,
}

impl Builder<'_> {
    fn skip(&mut self, what: &str) {
        let e = self.skipped.entry(what.to_string()).or_insert(json!(0));
        *e = json!(e.as_u64().unwrap_or(0) + 1);
    }

    /// Текстура по имени из материала → PNG в папке сцены. Возвращает (путь, ширина, высота).
    fn texture(&mut self, name: &str) -> Option<(String, u32, u32)> {
        self.texture_opts(name, false)
    }

    fn texture_opts(&mut self, name: &str, flow: bool) -> Option<(String, u32, u32)> {
        if let Some(t) = self.textures.get(name) {
            return t.clone();
        }
        let res = (|| {
            if name.starts_with("_rt_") {
                return None;
            }
            let bytes = self.files.get(&format!("materials/{name}.tex")).or_else(|| self.files.get(&format!("{name}.tex")))?;
            match read_tex_opts(&bytes, flow) {
                Ok(img) => {
                    let rel = format!("tex/{}.png", safe_name(name));
                    let path = self.out.join(&rel);
                    let _ = std::fs::create_dir_all(path.parent()?);
                    img.save(&path).ok()?;
                    Some((rel, img.width(), img.height()))
                }
                Err(e) => {
                    tracing::warn!("обои WE: текстура {name}: {e}");
                    None
                }
            }
        })();
        if res.is_none() {
            self.skip("textures");
        }
        self.textures.insert(name.to_string(), res.clone());
        res
    }

    fn material_texture(&mut self, material: &str) -> Option<(String, u32, u32, String)> {
        let m = self.files.json(material)?;
        let pass = m.get("passes")?.as_array()?.first()?;
        let tex = pass.get("textures")?.as_array()?.first()?.as_str()?.to_string();
        let blend = pass.get("blending").and_then(|b| b.as_str()).unwrap_or("translucent").to_string();
        let (src, w, h) = self.texture(&tex)?;
        Some((src, w, h, blend))
    }

    fn image_layer(&mut self, o: &Value) -> Option<Value> {
        let model_path = o.get("image")?.as_str()?;
        let Some(model) = self.files.json(model_path) else {
            // Встроенные служебные модели (слой-композиция и т.п.) — это эффекты на всю сцену.
            self.skip(if model_path.starts_with("models/util/") { "fullscreen_effects" } else { "images" });
            return None;
        };
        if model.get("puppet").is_some() {
            self.skip("puppet");
        }
        if model.get("fullscreen").and_then(|f| f.as_bool()) == Some(true) || model.get("passthrough").and_then(|f| f.as_bool()) == Some(true) {
            // Слой-эффект на весь экран (размытие, виньетка шейдером) — без шейдеров его не нарисовать.
            self.skip("fullscreen_effects");
            return None;
        }
        let material = model.get("material")?.as_str()?;
        let Some((src, tw, th, blend)) = self.material_texture(material) else {
            self.skip("images");
            return None;
        };
        let origin = vec2(o.get("origin"), [0.0, 0.0]);
        let size = vec2(o.get("size"), [tw as f64, th as f64]);
        let scale = vec2(o.get("scale"), [1.0, 1.0]);
        let angles = o.get("angles").map(nums).unwrap_or_default();
        let effects = o.get("effects").and_then(|e| e.as_array()).cloned().unwrap_or_default();
        let audio = effects.iter().any(|e| {
            let f = e.get("file").and_then(|f| f.as_str()).unwrap_or("").to_lowercase();
            f.contains("audio") || f.contains("pulse") || f.contains("bass")
        });
        let mut fx = vec![];
        for e in &effects {
            if e.get("visible").map(|v| val(v).as_bool() == Some(false)).unwrap_or(false) {
                continue;
            }
            match self.effect(e) {
                Some(v) => fx.push(v),
                None => self.skip("effects"),
            }
        }
        tracing::info!(
            "обои WE, слой «{}»: текстура {src} {tw}x{th}, место {:.0},{:.0}, размер {:.0}x{:.0}, масштаб {:.2}x{:.2}, эффектов {}{}",
            o.get("name").and_then(|n| n.as_str()).unwrap_or(""),
            origin[0], origin[1], size[0], size[1], scale[0], scale[1], fx.len(),
            if model.get("puppet").is_some() { ", кукла (рисую без анимации)" } else { "" }
        );
        Some(json!({
            "kind": "image",
            "name": o.get("name").and_then(|n| n.as_str()).unwrap_or(""),
            "src": src,
            "x": origin[0], "y": origin[1],
            "w": size[0], "h": size[1],
            "sx": scale[0], "sy": scale[1],
            "angle": angles.get(2).copied().unwrap_or(0.0),
            "alpha": num(o.get("alpha"), 1.0),
            "blend": if blend == "additive" { "additive" } else { "normal" },
            "depth": vec2(o.get("parallaxDepth"), [1.0, 1.0]),
            "visible": visibility(o.get("visible")),
            "audio": audio,
            "effects": fx,
        }))
    }

    /// Четыре самых частых встроенных эффекта переносятся своими шейдерами:
    /// волны, рябь воды, течение и покачивание. Остальные пропускаются.
    fn effect(&mut self, e: &Value) -> Option<Value> {
        let file = e.get("file")?.as_str()?;
        let kind = ["waterwaves", "waterripple", "waterflow", "shake"].into_iter().find(|k| file == format!("effects/{k}/effect.json"))?;
        let pass = e.get("passes").and_then(|p| p.as_array()).and_then(|p| p.first()).cloned().unwrap_or(json!({}));
        let texs: Vec<Option<String>> = pass
            .get("textures")
            .and_then(|t| t.as_array())
            .map(|a| a.iter().map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let flow = kind == "shake" || kind == "waterflow";
        let mask = texs.get(1).cloned().flatten().and_then(|t| self.texture_opts(&t, flow)).map(|t| t.0);
        let extra = texs.get(2).cloned().flatten().and_then(|t| self.texture(&t)).map(|t| t.0);
        // Без своей карты рябь и течение не работают.
        if (kind == "waterripple" && extra.is_none()) || (kind == "waterflow" && mask.is_none()) || (kind == "shake" && mask.is_none()) {
            return None;
        }
        let mut params = Map::new();
        if let Some(Value::Object(c)) = pass.get("constantshadervalues") {
            for (k, v) in c {
                params.insert(k.to_lowercase(), json!(nums(v)));
            }
        }
        let combos = pass.get("combos").cloned().unwrap_or(json!({}));
        Some(json!({ "type": kind, "mask": mask, "extra": extra, "params": params, "combos": combos }))
    }

    fn particle_layer(&mut self, o: &Value) -> Option<Value> {
        let p = self.files.json(o.get("particle")?.as_str()?)?;
        let material = p.get("material")?.as_str()?;
        let (src, tw, th, blend) = self.material_texture(material)?;
        let find = |list: &str, name: &str| -> Option<Value> {
            p.get(list)?.as_array()?.iter().find(|e| e.get("name").and_then(|n| n.as_str()).is_some_and(|n| n.contains(name))).cloned()
        };
        let emitter = p.get("emitter").and_then(|e| e.as_array()).and_then(|a| a.first()).cloned().unwrap_or(json!({}));
        let ov = o.get("instanceoverride").cloned().unwrap_or(json!({}));
        let rate = num(emitter.get("rate"), 10.0) * num(ov.get("rate"), 1.0);
        let dist = vec2(emitter.get("distancemax"), [0.0, 0.0]);
        let life = find("initializer", "lifetime").map(|i| [num(i.get("min"), 1.0), num(i.get("max"), 3.0)]).unwrap_or([1.0, 3.0]);
        let size = find("initializer", "size").map(|i| [num(i.get("min"), 10.0), num(i.get("max"), 20.0)]).unwrap_or([10.0, 20.0]);
        let size_k = num(ov.get("size"), 1.0);
        let (vmin, vmax) = find("initializer", "velocity")
            .map(|i| (vec2(i.get("min"), [-10.0, -10.0]), vec2(i.get("max"), [10.0, 10.0])))
            .unwrap_or(([-10.0, -10.0], [10.0, 10.0]));
        let speed_k = num(ov.get("speed"), 1.0);
        let color = find("initializer", "color").map(|i| nums(i.get("min").unwrap_or(&json!("255 255 255")))).unwrap_or(vec![255.0, 255.0, 255.0]);
        let gravity = find("operator", "movement").map(|m| vec2(m.get("gravity"), [0.0, 0.0])).unwrap_or([0.0, 0.0]);
        let fade = find("operator", "alphafade").map(|f| [num(f.get("fadeintime"), 0.1), num(f.get("fadeouttime"), 0.7)]).unwrap_or([0.1, 0.7]);
        let origin = vec2(o.get("origin"), [0.0, 0.0]);
        let _ = (tw, th);
        Some(json!({
            "kind": "particles",
            "name": o.get("name").and_then(|n| n.as_str()).unwrap_or(""),
            "src": src,
            "x": origin[0], "y": origin[1],
            "box": [dist[0], dist[1]],
            "rate": rate.clamp(0.0, 500.0),
            "max": num(p.get("maxcount"), 100.0).clamp(1.0, 2000.0) * num(ov.get("count"), 1.0),
            "life": life,
            "size": [size[0] * size_k, size[1] * size_k],
            "vmin": [vmin[0] * speed_k, vmin[1] * speed_k],
            "vmax": [vmax[0] * speed_k, vmax[1] * speed_k],
            "gravity": gravity,
            "color": color,
            "alpha": num(ov.get("alpha"), 1.0) * num(o.get("alpha"), 1.0),
            "fade": fade,
            "blend": if blend == "translucent" || blend == "normal" { "normal" } else { "additive" },
            "depth": vec2(o.get("parallaxDepth"), [1.0, 1.0]),
            "visible": visibility(o.get("visible")),
        }))
    }
}

/// Сводит scene.json к описанию слоёв и пишет его в `out/scene.shellplus.json`.
/// В WE слой может быть дочерним (поле `parent` — id другого объекта): тогда его положение, масштаб
/// и поворот заданы относительно родителя. Пересчитываем всё в координаты сцены, иначе такие слои
/// (часто голова, волосы, руки персонажа) уезжают за край или в угол.
fn with_world_transforms(objects: Vec<Value>) -> Vec<Value> {
    use std::collections::HashMap;
    let by_id: HashMap<i64, Value> = objects.iter().filter_map(|o| Some((o.get("id")?.as_i64()?, o.clone()))).collect();
    fn local(o: &Value) -> ([f64; 2], [f64; 2], f64) {
        let origin = vec2(o.get("origin"), [0.0, 0.0]);
        let scale = vec2(o.get("scale"), [1.0, 1.0]);
        let angle = o.get("angles").map(nums).unwrap_or_default().get(2).copied().unwrap_or(0.0);
        (origin, scale, angle)
    }
    fn world(o: &Value, by_id: &HashMap<i64, Value>, depth: u32) -> ([f64; 2], [f64; 2], f64, bool) {
        let (origin, scale, angle) = local(o);
        let hidden_self = matches!(o.get("visible"), Some(Value::Bool(false)));
        let parent = o.get("parent").and_then(|p| p.as_i64()).and_then(|id| by_id.get(&id));
        match parent {
            Some(p) if depth < 16 => {
                let (po, ps, pa, ph) = world(p, by_id, depth + 1);
                let (lx, ly) = (origin[0] * ps[0], origin[1] * ps[1]);
                let (c, sn) = (pa.cos(), pa.sin());
                ([po[0] + lx * c - ly * sn, po[1] + lx * sn + ly * c], [scale[0] * ps[0], scale[1] * ps[1]], angle + pa, hidden_self || ph)
            }
            _ => (origin, scale, angle, hidden_self),
        }
    }
    let mut with_parent = 0;
    let out: Vec<Value> = objects
        .into_iter()
        .map(|mut o| {
            if o.get("parent").and_then(|p| p.as_i64()).is_none() {
                return o;
            }
            with_parent += 1;
            let (wo, ws, wa, hidden) = world(&o, &by_id, 0);
            let z = o.get("origin").map(nums).unwrap_or_default().get(2).copied().unwrap_or(0.0);
            if let Some(m) = o.as_object_mut() {
                m.insert("origin".into(), json!(format!("{} {} {}", wo[0], wo[1], z)));
                m.insert("scale".into(), json!(format!("{} {} 1", ws[0], ws[1])));
                m.insert("angles".into(), json!(format!("0 0 {wa}")));
                if hidden {
                    m.insert("visible".into(), json!(false));
                }
            }
            o
        })
        .collect();
    if with_parent > 0 {
        tracing::info!("обои WE: дочерних слоёв {with_parent}, пересчитал их положение относительно родителей");
    }
    out
}

fn build_scene(files: &Files, out: &Path, properties: &Value) -> Result<(usize, Value), String> {
    let scene = files.json("scene.json").ok_or("в сцене нет scene.json")?;
    let general = scene.get("general").cloned().unwrap_or(json!({}));
    let proj = general.get("orthogonalprojection").cloned().unwrap_or(json!({}));
    let width = num(proj.get("width"), 1920.0);
    let height = num(proj.get("height"), 1080.0);
    let clear = general.get("clearcolor").map(nums).unwrap_or(vec![0.0, 0.0, 0.0]);
    let camera = scene.get("camera").and_then(|c| c.get("center")).map(nums).unwrap_or_default();
    let mut b = Builder { files, out, textures: HashMap::new(), skipped: Map::new() };
    let mut layers = vec![];
    let objects = with_world_transforms(scene.get("objects").and_then(|x| x.as_array()).cloned().unwrap_or_default());
    for o in objects {
        if o.get("image").is_some() {
            if let Some(l) = b.image_layer(&o) {
                layers.push(l);
            }
        } else if o.get("particle").is_some() {
            match b.particle_layer(&o) {
                Some(l) => layers.push(l),
                None => b.skip("particles"),
            }
        } else if o.get("text").is_some() {
            b.skip("text");
        } else if o.get("sound").is_some() {
            b.skip("sounds");
        } else if o.get("light").is_some() {
            b.skip("lights");
        } else {
            b.skip("other");
        }
        if o.to_string().contains("\"script\"") {
            b.skip("scripts");
        }
    }
    let count = layers.len();
    let skipped = Value::Object(b.skipped);
    let desc = json!({
        "width": width,
        "height": height,
        "clear": clear,
        "camera": [camera.first().copied().unwrap_or(0.0), camera.get(1).copied().unwrap_or(0.0)],
        "parallax": {
            "enabled": general.get("cameraparallax").map(|v| val(v).as_bool().unwrap_or(false)).unwrap_or(false),
            "amount": num(general.get("cameraparallaxamount"), 0.5),
            "delay": num(general.get("cameraparallaxdelay"), 0.1),
            "mouse": num(general.get("cameraparallaxmouseinfluence"), 0.5),
        },
        "layers": layers,
        "properties": properties,
        "skipped": skipped,
    });
    std::fs::write(out.join("scene.shellplus.json"), serde_json::to_vec_pretty(&desc).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok((count, skipped))
}

/// Импортирует папку обоев Wallpaper Engine (или путь к её project.json).
pub fn import(path: &str) -> Result<ImportResult, String> {
    let mut dir = PathBuf::from(path);
    if dir.is_file() {
        dir = dir.parent().ok_or("нет папки")?.to_path_buf();
    }
    let project: Value = std::fs::read(dir.join("project.json"))
        .map_err(|_| "в папке нет project.json — выбери папку обоев Wallpaper Engine".to_string())
        .and_then(|b| serde_json::from_slice(&b).map_err(|e| format!("project.json не читается: {e}")))?;
    let kind = project.get("type").and_then(|t| t.as_str()).unwrap_or("").to_lowercase();
    let title = project.get("title").and_then(|t| t.as_str()).unwrap_or("Обои Wallpaper Engine").to_string();
    let properties = project.get("general").and_then(|g| g.get("properties")).cloned().unwrap_or(json!({}));
    let file = project.get("file").and_then(|t| t.as_str()).unwrap_or("").to_string();
    match kind.as_str() {
        "video" => {
            let p = dir.join(&file);
            if !p.exists() {
                return Err(format!("нет файла видео {file}"));
            }
            Ok(ImportResult { kind: "video".into(), title, path: p.to_string_lossy().into_owned(), properties, skipped: json!({}), layers: 0 })
        }
        "web" => {
            let p = dir.join(if file.is_empty() { "index.html" } else { &file });
            Ok(ImportResult { kind: "html".into(), title, path: p.to_string_lossy().into_owned(), properties, skipped: json!({}), layers: 0 })
        }
        "scene" => {
            let pkg = match std::fs::read(dir.join("scene.pkg")) {
                Ok(b) => read_pkg(&b)?,
                Err(_) if dir.join("scene.json").exists() => HashMap::new(),
                Err(_) => return Err("в папке нет scene.pkg".into()),
            };
            let id = dir.file_name().map(|n| safe_name(&n.to_string_lossy())).unwrap_or_else(|| "scene".into());
            let out = crate::config::data_dir().join("we").join(id);
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let files = Files { pkg, dir: dir.clone() };
            let (layers, skipped) = build_scene(&files, &out, &properties)?;
            tracing::info!("обои WE «{title}»: слоёв {layers}, пропущено {skipped}");
            if layers == 0 {
                return Err("в сцене не нашлось слоёв, которые получилось бы нарисовать".into());
            }
            Ok(ImportResult { kind: "scene".into(), title, path: out.to_string_lossy().into_owned(), properties, skipped, layers })
        }
        "application" => Err("это обои-программа: их Wallpaper Engine запускает как отдельный exe, такое не переносится".into()),
        other => Err(format!("неизвестный тип обоев «{other}»")),
    }
}

#[cfg(test)]
mod parent_tests {
    use super::*;
    #[test]
    fn child_is_moved_by_parent() {
        let objs = vec![
            json!({"id": 1, "origin": "100 200 0", "scale": "2 2 1", "angles": "0 0 0"}),
            json!({"id": 2, "parent": 1, "origin": "10 5 0", "scale": "1 1 1", "image": "x"}),
        ];
        let out = with_world_transforms(objs);
        let o = vec2(out[1].get("origin"), [0.0, 0.0]);
        assert_eq!(o, [120.0, 210.0]);
        assert_eq!(vec2(out[1].get("scale"), [0.0, 0.0]), [2.0, 2.0]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s_i32(s: &str) -> Vec<u8> {
        let mut v = (s.len() as i32).to_le_bytes().to_vec();
        v.extend_from_slice(s.as_bytes());
        v
    }

    fn make_pkg(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut head = s_i32("PKGV0019");
        head.extend((files.len() as i32).to_le_bytes());
        let mut data = vec![];
        for (name, bytes) in files {
            head.extend(s_i32(name));
            head.extend((data.len() as i32).to_le_bytes());
            head.extend((bytes.len() as i32).to_le_bytes());
            data.extend_from_slice(bytes);
        }
        head.extend(data);
        head
    }

    fn nul(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    }

    /// Текстура TEXB0003: картинка 2×2 RGBA, по желанию сжатая LZ4, либо PNG внутри.
    fn make_tex(png: bool, lz4: bool) -> Vec<u8> {
        let mut t = nul("TEXV0005");
        t.extend(nul("TEXI0001"));
        for v in [0i32, 0, 4, 4, 2, 2, 0] {
            t.extend(v.to_le_bytes()); // формат, флаги, размер текстуры, размер картинки, неизвестное
        }
        t.extend(nul("TEXB0003"));
        t.extend(1i32.to_le_bytes()); // картинок
        let (fif, payload, w) = if png {
            let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]));
            let mut buf = std::io::Cursor::new(vec![]);
            img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
            (13i32, buf.into_inner(), 2)
        } else {
            // 4×4 сырые пиксели, из них настоящая картинка 2×2
            (-1i32, (0..16).flat_map(|i| [i as u8, 0, 0, 255]).collect::<Vec<u8>>(), 4)
        };
        t.extend(fif.to_le_bytes());
        t.extend(1i32.to_le_bytes()); // мипмапов
        t.extend((w as i32).to_le_bytes());
        t.extend((w as i32).to_le_bytes());
        let body = if lz4 { lz4_flex::block::compress(&payload) } else { payload.clone() };
        t.extend((lz4 as i32).to_le_bytes());
        t.extend((payload.len() as i32).to_le_bytes());
        t.extend((body.len() as i32).to_le_bytes());
        t.extend(body);
        t
    }

    #[test]
    fn tex_raw_lz4_and_png() {
        let img = read_tex(&make_tex(false, true)).unwrap();
        assert_eq!((img.width(), img.height()), (2, 2));
        assert_eq!(img.get_pixel(1, 1).0, [5, 0, 0, 255]);
        let img = read_tex(&make_tex(true, false)).unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [10, 20, 30, 255]);
    }

    #[test]
    fn dxt1_block() {
        // Два цвета: белый и чёрный, все пиксели — индекс 0 (белый).
        let blk = [0xFF, 0xFF, 0x00, 0x00, 0, 0, 0, 0];
        let mut px = [[0u8; 4]; 16];
        bc1(&blk, &mut px, true);
        assert_eq!(px[5], [255, 255, 255, 255]);
    }

    #[test]
    fn scene_import_end_to_end() {
        let scene = json!({
            "general": {"orthogonalprojection": {"width": 1920, "height": 1080}, "clearcolor": "0 0 0", "cameraparallax": true},
            "objects": [
                {"name": "bg", "image": "models/bg.json", "origin": "960 540 0", "size": "1920 1080", "parallaxDepth": "0.5 0.5",
                 "visible": {"user": {"name": "background", "condition": "0"}, "value": true},
                 "effects": [{"file": "effects/shake/effect.json"}]},
                {"name": "dust", "particle": "particles/dust.json", "origin": "960 540 0"},
                {"name": "clock", "text": {"value": "12:00", "script": "x"}},
            ]
        });
        let pkg = make_pkg(&[
            ("scene.json", serde_json::to_vec(&scene).unwrap()),
            ("models/bg.json", br#"{"material":"materials/bg.json"}"#.to_vec()),
            ("materials/bg.json", br#"{"passes":[{"textures":["bg"],"blending":"translucent"}]}"#.to_vec()),
            ("materials/bg.tex", make_tex(false, true)),
            ("particles/dust.json", br#"{"material":"materials/dot.json","maxcount":50,"emitter":[{"rate":5,"distancemax":"500 200 0"}],
                "initializer":[{"name":"lifetimerandom","min":2,"max":4}],"operator":[{"name":"movement","gravity":"0 -20 0"}]}"#.to_vec()),
            ("materials/dot.json", br#"{"passes":[{"textures":["dot"],"blending":"additive"}]}"#.to_vec()),
            ("materials/dot.tex", make_tex(true, false)),
        ]);
        let tmp = std::env::temp_dir().join(format!("we-test-{}", std::process::id()));
        let src = tmp.join("12345");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("scene.pkg"), pkg).unwrap();
        std::fs::write(src.join("project.json"), br#"{"type":"scene","title":"Test","file":"scene.json","general":{"properties":{"background":{"type":"combo","value":"0"}}}}"#).unwrap();
        let out = tmp.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let pkg = read_pkg(&std::fs::read(src.join("scene.pkg")).unwrap()).unwrap();
        let files = Files { pkg, dir: src.clone() };
        let (n, skipped) = build_scene(&files, &out, &json!({})).unwrap();
        assert_eq!(n, 2);
        assert_eq!(skipped["text"], 1);
        assert_eq!(skipped["effects"], 1); // shake без маски
        let desc: Value = serde_json::from_slice(&std::fs::read(out.join("scene.shellplus.json")).unwrap()).unwrap();
        assert_eq!(desc["layers"][0]["visible"]["prop"], "background");
        assert_eq!(desc["layers"][0]["visible"]["eq"], "0");
        assert_eq!(desc["layers"][1]["kind"], "particles");
        assert_eq!(desc["layers"][1]["blend"], "additive");
        assert!(out.join("tex/bg.png").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
