//! Programas de varios archivos (`tests/proyectos`): cada carpeta tiene un `principal.clb`
//! que importa a los demás. Su salida debe coincidir con `esperado.salida` (y su error con
//! `esperado.error`), compilado y traducido a Python. Si hay `esperado.pruebas`, es la salida
//! de `culebra probar`.

mod comun;

use std::fs;
use std::path::Path;
use std::process::Command;

fn leer(ruta: &Path) -> String {
    fs::read_to_string(ruta)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

fn limpio(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

#[test]
fn los_proyectos_de_varios_archivos_dan_la_salida_esperada() {
    let culebra = env!("CARGO_BIN_EXE_culebra");
    let python = comun::python();
    let mut carpetas: Vec<_> = fs::read_dir("tests/proyectos")
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    carpetas.sort();
    let mut fallas = Vec::new();
    for carpeta in carpetas {
        // Rutas con / para que los mensajes no dependan del sistema.
        let principal = format!(
            "tests/proyectos/{}/principal.clb",
            carpeta.file_name().unwrap().to_string_lossy()
        );
        let salida = leer(&carpeta.join("esperado.salida"));
        let error = leer(&carpeta.join("esperado.error"));
        let corrida = Command::new(culebra)
            .args(["correr", &principal])
            .output()
            .unwrap();
        if limpio(&corrida.stdout) != salida || limpio(&corrida.stderr) != error {
            fallas.push(format!(
                "{principal}:\n--- esperado\n{salida}{error}--- obtenido\n{}{}",
                limpio(&corrida.stdout),
                limpio(&corrida.stderr)
            ));
        }
        // La traducción a Python junta los mismos archivos y da lo mismo al ejecutar.
        let traduccion = Command::new(culebra)
            .args(["traducir", "--a", "python", &principal])
            .output()
            .unwrap();
        if let Some(python) = &python
            && traduccion.status.success()
        {
            let script = std::env::temp_dir().join(format!(
                "culebra-proyecto-{}-{}.py",
                std::process::id(),
                carpeta.file_name().unwrap().to_string_lossy()
            ));
            fs::write(&script, &traduccion.stdout).unwrap();
            let en_python = Command::new(python)
                .arg(&script)
                .env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .output()
                .unwrap();
            let _ = fs::remove_file(&script);
            if limpio(&en_python.stdout) != salida || limpio(&en_python.stderr) != error {
                fallas.push(format!(
                    "{principal} en Python:\n--- esperado\n{salida}{error}--- obtenido\n{}{}",
                    limpio(&en_python.stdout),
                    limpio(&en_python.stderr)
                ));
            }
        }
        let pruebas = carpeta.join("esperado.pruebas");
        if pruebas.exists() {
            let corrida = Command::new(culebra)
                .args(["probar", &principal])
                .output()
                .unwrap();
            if limpio(&corrida.stdout) != leer(&pruebas) {
                fallas.push(format!(
                    "{principal} (probar):\n--- esperado\n{}--- obtenido\n{}",
                    leer(&pruebas),
                    limpio(&corrida.stdout)
                ));
            }
        }
    }
    assert!(fallas.is_empty(), "\n{}", fallas.join("\n"));
}

#[test]
fn probar_dice_que_prueba_fallo_y_donde() {
    let carpeta = std::env::temp_dir().join(format!("culebra-probar-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let archivo = carpeta.join("cuentas.clb");
    fs::write(
        &archivo,
        "función prueba_bien():\n    afirmar(1 + 1 == 2)\n\nfunción prueba_mal():\n    afirmar(2 * 2 == 5, \"cuentas raras\")\n",
    )
    .unwrap();
    let corrida = Command::new(env!("CARGO_BIN_EXE_culebra"))
        .arg("probar")
        .arg(&archivo)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&carpeta);
    assert!(!corrida.status.success());
    assert_eq!(
        limpio(&corrida.stdout),
        "bien    prueba_bien\nFALLÓ   prueba_mal: la afirmación falló: cuentas raras\n         --> cuentas.clb:5\n\n2 pruebas: 1 bien, 1 falló\n"
    );
}

#[test]
fn culebra_nuevo_crea_un_proyecto_que_corre_y_se_prueba() {
    let base = std::env::temp_dir().join(format!("culebra-nuevo-{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    let culebra = env!("CARGO_BIN_EXE_culebra");
    let creado = Command::new(culebra)
        .args(["nuevo", "saludo"])
        .current_dir(&base)
        .output()
        .unwrap();
    assert!(creado.status.success(), "{}", limpio(&creado.stderr));
    let carpeta = base.join("saludo");
    assert!(carpeta.join("culebra.toml").is_file());
    let corrida = Command::new(culebra)
        .arg("correr")
        .current_dir(&carpeta)
        .output()
        .unwrap();
    assert_eq!(
        limpio(&corrida.stdout),
        "¡Hola, mundo!\n",
        "{}",
        limpio(&corrida.stderr)
    );
    let pruebas = Command::new(culebra)
        .arg("probar")
        .current_dir(&carpeta)
        .output()
        .unwrap();
    assert!(limpio(&pruebas.stdout).ends_with("1 prueba, bien\n"));
    let otra_vez = Command::new(culebra)
        .args(["nuevo", "saludo"])
        .current_dir(&base)
        .output()
        .unwrap();
    assert!(!otra_vez.status.success());
    let _ = fs::remove_dir_all(&base);
}
