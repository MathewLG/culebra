//! Programas que usan crates de Rust (`tests/crates`).
//!
//! Sin internet no se pueden descargar los crates, así que cada programa se compila contra
//! una imitación del crate con sus mismas firmas (`tests/crates/imitaciones`). Con
//! `CULEBRA_CRATES_RED=1`, además se compila con cargo y los crates de verdad.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn culebra() -> Command {
    Command::new(env!("CARGO_BIN_EXE_culebra"))
}

fn programas() -> Vec<PathBuf> {
    let mut programas: Vec<PathBuf> = fs::read_dir("tests/crates")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "clb"))
        .collect();
    programas.sort();
    programas
}

fn esperado(programa: &Path) -> String {
    fs::read_to_string(programa.with_extension("salida")).unwrap()
}

#[test]
fn los_programas_con_crates_compilan_contra_las_imitaciones() {
    let carpeta = env::temp_dir().join(format!("culebra-imitaciones-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let mut externos = Vec::new();
    for imitacion in fs::read_dir("tests/crates/imitaciones").unwrap() {
        let imitacion = imitacion.unwrap().path();
        let nombre = imitacion
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let biblioteca = carpeta.join(format!("lib{nombre}.rlib"));
        let estado = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "lib",
                "--crate-name",
                &nombre,
            ])
            .arg(&imitacion)
            .arg("-o")
            .arg(&biblioteca)
            .status()
            .unwrap();
        assert!(estado.success(), "no compiló la imitación {nombre}");
        externos.push(format!("{nombre}={}", biblioteca.display()));
    }

    for programa in programas() {
        let rust = culebra().arg("ver-rust").arg(&programa).output().unwrap();
        assert!(
            rust.status.success(),
            "{}",
            String::from_utf8_lossy(&rust.stderr)
        );
        let fuente = carpeta.join("main.rs");
        fs::write(&fuente, &rust.stdout).unwrap();
        let ejecutable = carpeta.join(format!("programa{}", env::consts::EXE_SUFFIX));
        let mut rustc = Command::new("rustc");
        rustc
            .args(["--edition", "2021"])
            .arg(&fuente)
            .arg("-o")
            .arg(&ejecutable);
        for externo in &externos {
            rustc.arg("--extern").arg(externo);
        }
        let compilado = rustc.output().unwrap();
        assert!(
            compilado.status.success(),
            "{}: el Rust generado no compiló\n{}",
            programa.display(),
            String::from_utf8_lossy(&compilado.stderr)
        );
        let salida = Command::new(&ejecutable).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&salida.stdout),
            esperado(&programa),
            "{}",
            programa.display()
        );
    }
    let _ = fs::remove_dir_all(&carpeta);
}

#[test]
fn los_programas_con_crates_corren_con_los_crates_de_verdad() {
    if env::var("CULEBRA_CRATES_RED").is_err() {
        eprintln!("sin CULEBRA_CRATES_RED=1 no se descargan crates; se omite esta prueba");
        return;
    }
    for programa in programas() {
        let salida = culebra().arg("correr").arg(&programa).output().unwrap();
        assert!(
            salida.status.success(),
            "{}\n{}",
            programa.display(),
            String::from_utf8_lossy(&salida.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&salida.stdout),
            esperado(&programa),
            "{}",
            programa.display()
        );
    }
}

#[test]
fn un_programa_con_crates_no_se_traduce_a_python() {
    let salida = culebra()
        .args(["traducir", "--a", "python", "tests/crates/strsim.clb"])
        .output()
        .unwrap();
    assert!(!salida.status.success());
    assert!(String::from_utf8_lossy(&salida.stderr).contains("que no existe en Python"));
}
