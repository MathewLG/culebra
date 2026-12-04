//! Proyectos de Culebra: una carpeta con `culebra.toml`, que `culebra nuevo` crea.
//!
//! ```toml
//! [proyecto]
//! nombre = "saludo"
//! version = "0.1.0"
//! edicion = "2027"
//!
//! [crates]
//! strsim = "0.11"
//! ```
//!
//! El manifiesto usa un subconjunto de TOML: secciones y líneas `clave = "valor"`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MANIFIESTO: &str = "culebra.toml";
pub const BLOQUEO: &str = "culebra.lock";

#[derive(Debug, Clone, PartialEq)]
pub struct Proyecto {
    pub raiz: PathBuf,
    pub nombre: String,
    pub version: String,
    /// Las versiones de los crates de Rust, para los `usar rust::nombre` sin versión.
    pub crates: BTreeMap<String, String>,
}

impl Proyecto {
    /// El archivo con la función principal.
    pub fn principal(&self) -> PathBuf {
        self.raiz.join("src").join("principal.clb")
    }
}

/// El proyecto de la carpeta `desde` o de la más cercana hacia arriba que tenga un
/// `culebra.toml`.
pub fn buscar(desde: &Path) -> Option<Result<Proyecto, String>> {
    let mut carpeta = Some(desde);
    while let Some(actual) = carpeta {
        let manifiesto = actual.join(MANIFIESTO);
        if manifiesto.is_file() {
            return Some(
                std::fs::read_to_string(&manifiesto)
                    .map_err(|e| format!("error: no pude leer {}: {e}", manifiesto.display()))
                    .and_then(|texto| leer(&texto, actual)),
            );
        }
        carpeta = actual.parent();
    }
    None
}

/// Lee un `culebra.toml`.
pub fn leer(texto: &str, raiz: &Path) -> Result<Proyecto, String> {
    let mut seccion = String::new();
    let mut proyecto = BTreeMap::new();
    let mut crates = BTreeMap::new();
    for (numero, linea) in texto.lines().enumerate() {
        let error =
            |mensaje: &str| format!("error en {MANIFIESTO}, línea {}: {mensaje}", numero + 1);
        let linea = linea.split('#').next().unwrap_or("").trim();
        if linea.is_empty() {
            continue;
        }
        if let Some(nombre) = linea.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            seccion = nombre.trim().to_string();
            if !matches!(seccion.as_str(), "proyecto" | "crates") {
                return Err(error(&format!(
                    "no conozco la sección [{seccion}]; las secciones son [proyecto] y [crates]"
                )));
            }
            continue;
        }
        let Some((clave, valor)) = linea.split_once('=') else {
            return Err(error("esperaba una línea como clave = \"valor\""));
        };
        let clave = clave.trim().to_string();
        let valor = valor.trim();
        let Some(valor) = valor.strip_prefix('"').and_then(|v| v.strip_suffix('"')) else {
            return Err(error("el valor va entre comillas dobles"));
        };
        match seccion.as_str() {
            "proyecto" => {
                if !matches!(clave.as_str(), "nombre" | "version" | "edicion") {
                    return Err(error(&format!(
                        "no conozco la clave '{clave}'; en [proyecto] van nombre, version y edicion"
                    )));
                }
                proyecto.insert(clave, valor.to_string());
            }
            "crates" => {
                crates.insert(clave, valor.to_string());
            }
            _ => {
                return Err(error(
                    "esta línea va dentro de una sección, como [proyecto]",
                ));
            }
        }
    }
    let nombre = proyecto
        .remove("nombre")
        .ok_or_else(|| format!("error en {MANIFIESTO}: a [proyecto] le falta el nombre"))?;
    if let Some(edicion) = proyecto.get("edicion")
        && edicion != "2027"
    {
        return Err(format!(
            "error en {MANIFIESTO}: no conozco la edición {edicion}; la única es 2027"
        ));
    }
    Ok(Proyecto {
        raiz: raiz.to_path_buf(),
        nombre,
        version: proyecto
            .remove("version")
            .unwrap_or_else(|| "0.1.0".to_string()),
        crates,
    })
}

/// Crea la carpeta de un proyecto nuevo.
pub fn crear(carpeta: &Path) -> Result<(), String> {
    let nombre = carpeta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let valido = nombre
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && nombre
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !valido {
        return Err(format!(
            "error: '{nombre}' no sirve como nombre de proyecto; usa letras, números, _ y -"
        ));
    }
    if carpeta.exists() {
        return Err(format!("error: ya existe {}", carpeta.display()));
    }
    let src = carpeta.join("src");
    std::fs::create_dir_all(&src)
        .map_err(|e| format!("error: no pude crear {}: {e}", src.display()))?;
    let archivos = [
        (
            carpeta.join(MANIFIESTO),
            format!(
                "[proyecto]\nnombre = \"{nombre}\"\nversion = \"0.1.0\"\nedicion = \"2027\"\n\n# Las versiones de los crates de Rust que usa el programa:\n[crates]\n"
            ),
        ),
        (
            src.join("principal.clb"),
            "función saludo(nombre: Texto) -> Texto:\n    regresa \"¡Hola, {nombre}!\"\n\nfunción principal():\n    imprimir(saludo(\"mundo\"))\n\nfunción prueba_saludo():\n    afirmar(saludo(\"Ana\") == \"¡Hola, Ana!\")\n"
                .to_string(),
        ),
        (carpeta.join(".gitignore"), "/objetivo\n".to_string()),
    ];
    for (ruta, contenido) in archivos {
        std::fs::write(&ruta, contenido)
            .map_err(|e| format!("error: no pude escribir {}: {e}", ruta.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_un_manifiesto() {
        let proyecto = leer(
            "[proyecto]\nnombre = \"saludo\"  # comentario\nversion = \"1.2.0\"\nedicion = \"2027\"\n\n[crates]\nstrsim = \"0.11\"\n",
            Path::new("/tmp/saludo"),
        )
        .unwrap();
        assert_eq!(proyecto.nombre, "saludo");
        assert_eq!(proyecto.version, "1.2.0");
        assert_eq!(proyecto.crates["strsim"], "0.11");
        assert_eq!(
            proyecto.principal(),
            Path::new("/tmp/saludo/src/principal.clb")
        );
    }

    #[test]
    fn explica_lo_que_esta_mal_en_el_manifiesto() {
        let error = leer("[proyecto]\nnombre = saludo\n", Path::new(".")).unwrap_err();
        assert!(
            error.contains("línea 2") && error.contains("comillas"),
            "{error}"
        );
        let error = leer("[dependencias]\n", Path::new(".")).unwrap_err();
        assert!(error.contains("[dependencias]"), "{error}");
        let error = leer("[proyecto]\nversion = \"1\"\n", Path::new(".")).unwrap_err();
        assert!(error.contains("le falta el nombre"), "{error}");
    }
}
