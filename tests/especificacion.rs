//! La suite de compatibilidad: cada ejemplo de `docs/especificacion.md` que trae su salida
//! se compila, se ejecuta y se traduce a Python, y los tres resultados deben coincidir con
//! lo que dice el documento. Un ejemplo seguido de un bloque `error` no debe compilar, y su
//! mensaje debe empezar con esa línea; uno seguido de `ejecucion` debe fallar al correr con
//! ese mensaje, después de imprimir su `salida`.

mod comun;

use std::fs;
use std::path::Path;
use std::process::Command;

struct Ejemplo {
    linea: usize,
    codigo: String,
    salida: Option<String>,
    error: Option<String>,
    ejecucion: Option<String>,
}

/// Los bloques de código del documento, con su tipo, su texto y la línea donde empiezan.
fn bloques(texto: &str) -> Vec<(String, String, usize)> {
    let mut bloques = Vec::new();
    let mut actual: Option<(String, String, usize)> = None;
    for (indice, linea) in texto.lines().enumerate() {
        match (&mut actual, linea.strip_prefix("```")) {
            (None, Some(tipo)) => actual = Some((tipo.to_string(), String::new(), indice + 1)),
            (Some(_), Some("")) => bloques.extend(actual.take()),
            (Some((_, contenido, _)), _) => {
                contenido.push_str(linea);
                contenido.push('\n');
            }
            (None, None) => {}
        }
    }
    bloques
}

fn ejemplos() -> Vec<Ejemplo> {
    let ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/especificacion.md");
    let texto = fs::read_to_string(ruta).unwrap();
    let bloques = bloques(&texto);
    let mut ejemplos = Vec::new();
    for (i, (tipo, codigo, linea)) in bloques.iter().enumerate() {
        if tipo != "culebra" {
            continue;
        }
        let mut ejemplo = Ejemplo {
            linea: *linea,
            codigo: codigo.clone(),
            salida: None,
            error: None,
            ejecucion: None,
        };
        for (tipo, contenido, _) in bloques.iter().skip(i + 1) {
            match tipo.as_str() {
                "salida" => ejemplo.salida = Some(contenido.clone()),
                "error" => ejemplo.error = Some(contenido.trim_end().to_string()),
                "ejecucion" => ejemplo.ejecucion = Some(contenido.trim_end().to_string()),
                _ => break,
            }
        }
        ejemplos.push(ejemplo);
    }
    ejemplos
}

fn primera_linea(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .lines()
        .next()
        .unwrap_or("")
        .to_string()
}

fn limpio(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

#[test]
fn los_ejemplos_de_la_especificacion_hacen_lo_que_dicen() {
    let culebra = env!("CARGO_BIN_EXE_culebra");
    let python = comun::python();
    let carpeta =
        std::env::temp_dir().join(format!("culebra-especificacion-{}", std::process::id()));
    fs::create_dir_all(&carpeta).unwrap();
    let ejemplos = ejemplos();
    assert!(
        ejemplos.len() >= 20,
        "el documento tiene {} ejemplos",
        ejemplos.len()
    );
    let mut fallas = Vec::new();
    for ejemplo in &ejemplos {
        let donde = format!("docs/especificacion.md:{}", ejemplo.linea);
        let archivo = carpeta.join(format!("ejemplo_{}.clb", ejemplo.linea));
        fs::write(&archivo, &ejemplo.codigo).unwrap();
        if let Some(error) = &ejemplo.error {
            let revision = Command::new(culebra)
                .arg("ver-rust")
                .arg(&archivo)
                .output()
                .unwrap();
            let obtenido = primera_linea(&revision.stderr);
            if revision.status.success() || obtenido != *error {
                fallas.push(format!(
                    "{donde}: esperaba\n  {error}\ny obtuve\n  {obtenido}"
                ));
            }
            continue;
        }
        let Some(salida) = &ejemplo.salida else {
            continue;
        };
        let mut corridas = vec![(
            "compilado",
            Command::new(culebra)
                .arg("correr")
                .arg(&archivo)
                .output()
                .unwrap(),
        )];
        if let Some(python) = &python {
            let traduccion = Command::new(culebra)
                .args(["traducir", "--a", "python"])
                .arg(&archivo)
                .output()
                .unwrap();
            let script = carpeta.join(format!("ejemplo_{}.py", ejemplo.linea));
            fs::write(&script, &traduccion.stdout).unwrap();
            corridas.push((
                "en Python",
                Command::new(python)
                    .arg(&script)
                    .env("PYTHONIOENCODING", "utf-8")
                    .env("PYTHONUTF8", "1")
                    .output()
                    .unwrap(),
            ));
        }
        for (como, corrida) in corridas {
            let obtenida = limpio(&corrida.stdout);
            if obtenida != *salida {
                fallas.push(format!(
                    "{donde} ({como}): esperaba\n{salida}y obtuve\n{obtenida}{}",
                    limpio(&corrida.stderr)
                ));
                continue;
            }
            match &ejemplo.ejecucion {
                Some(error) => {
                    let obtenido = primera_linea(&corrida.stderr);
                    if corrida.status.success() || obtenido != *error {
                        fallas.push(format!(
                            "{donde} ({como}): esperaba el error\n  {error}\ny obtuve\n  {obtenido}"
                        ));
                    }
                }
                None if !corrida.status.success() => {
                    fallas.push(format!(
                        "{donde} ({como}): falló\n{}",
                        limpio(&corrida.stderr)
                    ));
                }
                None => {}
            }
        }
    }
    let _ = fs::remove_dir_all(&carpeta);
    assert!(fallas.is_empty(), "\n{}", fallas.join("\n\n"));
}
