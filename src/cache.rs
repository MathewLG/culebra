//! Los ejecutables ya compilados, para que `culebra correr` no llame a rustc otra vez si el
//! programa no cambió.
//!
//! La clave es un resumen del Rust generado y de la versión de Culebra, así que cualquier
//! cambio en el programa, o en el compilador, da otra clave. Se guardan los
//! `MAXIMO_DE_ENTRADAS` más recientes. `CULEBRA_SIN_CACHE` lo apaga y `CULEBRA_CACHE` cambia
//! la carpeta.

use std::fs;
use std::path::{Path, PathBuf};

const MAXIMO_DE_ENTRADAS: usize = 100;

/// La carpeta del caché, según el sistema: `~/.cache/culebra` en Linux,
/// `~/Library/Caches/culebra` en macOS y `%LOCALAPPDATA%\culebra\cache` en Windows.
pub fn carpeta() -> Option<PathBuf> {
    let variable = |nombre: &str| std::env::var_os(nombre).filter(|v| !v.is_empty());
    if variable("CULEBRA_SIN_CACHE").is_some() {
        return None;
    }
    if let Some(propia) = variable("CULEBRA_CACHE") {
        return Some(PathBuf::from(propia));
    }
    if cfg!(windows) {
        return variable("LOCALAPPDATA")
            .map(|base| PathBuf::from(base).join("culebra").join("cache"));
    }
    if cfg!(target_os = "macos") {
        return variable("HOME").map(|casa| PathBuf::from(casa).join("Library/Caches/culebra"));
    }
    variable("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| variable("HOME").map(|casa| PathBuf::from(casa).join(".cache")))
        .map(|base| base.join("culebra"))
}

/// Un resumen de 128 bits del código y de la versión de Culebra, en hexadecimal. Usa dos
/// FNV-1a independientes: no tiene que resistir a nadie, solo no repetirse por accidente,
/// y da lo mismo con cualquier versión de Rust.
pub fn clave(codigo: &str) -> String {
    let mut a: u64 = 0xcbf2_9ce4_8422_2325;
    let mut b: u64 = 0x6c62_272e_07bb_0142;
    let version = env!("CARGO_PKG_VERSION");
    for byte in version.bytes().chain([0]).chain(codigo.bytes()) {
        a = (a ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        b = (b ^ u64::from(byte))
            .wrapping_mul(0x0000_0100_0000_01b3)
            .rotate_left(5);
    }
    format!("{a:016x}{b:016x}{:x}", codigo.len())
}

fn ruta(carpeta: &Path, clave: &str) -> PathBuf {
    carpeta.join(format!("{clave}{}", std::env::consts::EXE_SUFFIX))
}

/// El ejecutable guardado con esa clave, si existe.
pub fn buscar(clave: &str) -> Option<PathBuf> {
    let ruta = ruta(&carpeta()?, clave);
    ruta.is_file().then_some(ruta)
}

/// Guarda una copia del ejecutable. Si algo falla, el caché simplemente no se usa.
pub fn guardar(clave: &str, ejecutable: &Path) {
    let Some(carpeta) = carpeta() else {
        return;
    };
    if fs::create_dir_all(&carpeta).is_err() {
        return;
    }
    // Se copia con otro nombre y se renombra, para que otro proceso nunca vea una copia a
    // medias.
    let temporal = carpeta.join(format!("{clave}.{}.tmp", std::process::id()));
    if fs::copy(ejecutable, &temporal).is_err()
        || fs::rename(&temporal, ruta(&carpeta, clave)).is_err()
    {
        let _ = fs::remove_file(&temporal);
        return;
    }
    limpiar(&carpeta);
}

/// Borra los más viejos si hay más de `MAXIMO_DE_ENTRADAS`.
fn limpiar(carpeta: &Path) {
    let Ok(entradas) = fs::read_dir(carpeta) else {
        return;
    };
    let mut archivos: Vec<(std::time::SystemTime, PathBuf)> = entradas
        .flatten()
        .filter_map(|entrada| {
            let modificado = entrada.metadata().ok()?.modified().ok()?;
            Some((modificado, entrada.path()))
        })
        .collect();
    if archivos.len() <= MAXIMO_DE_ENTRADAS {
        return;
    }
    archivos.sort();
    for (_, ruta) in &archivos[..archivos.len() - MAXIMO_DE_ENTRADAS] {
        let _ = fs::remove_file(ruta);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_clave_cambia_con_el_codigo_y_es_estable() {
        assert_eq!(clave("fn main() {}"), clave("fn main() {}"));
        assert_ne!(clave("fn main() {}"), clave("fn main() { }"));
        assert_eq!(clave("").len(), 33);
    }
}
