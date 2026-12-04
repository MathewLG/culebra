//! Código compartido por las pruebas que generan casos al azar.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// Generador de números pseudoaleatorios (xorshift64*). Con la misma semilla produce
/// siempre la misma secuencia, así que cualquier falla se puede reproducir.
pub struct Azar(u64);

impl Azar {
    pub fn nuevo(semilla: u64) -> Self {
        // Mezcla la semilla para que semillas consecutivas no den secuencias parecidas.
        let mut estado = semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
        if estado == 0 {
            estado = 1;
        }
        Azar(estado)
    }

    pub fn siguiente(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Un número entre 0 y `n - 1`.
    pub fn hasta(&mut self, n: usize) -> usize {
        (self.siguiente() % n.max(1) as u64) as usize
    }

    /// Verdadero con probabilidad `porcentaje` / 100.
    pub fn probabilidad(&mut self, porcentaje: u64) -> bool {
        self.siguiente() % 100 < porcentaje
    }

    pub fn elegir<'a, T>(&mut self, opciones: &'a [T]) -> &'a T {
        &opciones[self.hasta(opciones.len())]
    }
}

/// Las semillas de una prueba. `CULEBRA_SEMILLA` repite un solo caso; `variable_cantidad`
/// cambia cuántos casos se generan (el CI corre más que una ejecución local).
pub fn semillas(variable_cantidad: &str, por_defecto: u64) -> Vec<u64> {
    if let Some(semilla) = env::var("CULEBRA_SEMILLA")
        .ok()
        .and_then(|s| s.parse().ok())
    {
        return vec![semilla];
    }
    let cantidad = env::var(variable_cantidad)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(por_defecto);
    (1..=cantidad).collect()
}

/// Ejecuta un comando y lo detiene si tarda más que `limite`. Devuelve `None` si se
/// detuvo por tiempo.
pub fn ejecutar_con_limite(comando: &mut Command, limite: Duration) -> Option<Output> {
    let mut hijo = comando
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("no pude lanzar el proceso");
    let inicio = Instant::now();
    loop {
        if hijo
            .try_wait()
            .expect("no pude esperar al proceso")
            .is_some()
        {
            return Some(hijo.wait_with_output().expect("no pude leer la salida"));
        }
        if inicio.elapsed() > limite {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Guarda un caso que falló en `target/casos-fallidos` para poder revisarlo después.
pub fn guardar_caso(nombre: &str, contenido: &str) -> PathBuf {
    let carpeta = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("casos-fallidos");
    let _ = fs::create_dir_all(&carpeta);
    let ruta = carpeta.join(nombre);
    let _ = fs::write(&ruta, contenido);
    ruta
}

/// Compila y ejecuta un programa de Culebra con la herramienta de línea de comandos, tal
/// como lo haría un usuario.
pub fn correr_culebra(fuente: &str, nombre: &str, limite: Duration) -> Option<Output> {
    let carpeta = env::temp_dir().join(format!("culebra-azar-{}", std::process::id()));
    fs::create_dir_all(&carpeta).expect("no pude crear la carpeta temporal");
    let archivo = carpeta.join(nombre);
    fs::write(&archivo, fuente).expect("no pude escribir el programa");
    let mut comando = Command::new(env!("CARGO_BIN_EXE_culebra"));
    // Con varios hilos los ciclos repartidos corren en paralelo aunque haya un solo núcleo.
    comando
        .arg("correr")
        .arg(&archivo)
        .env("CULEBRA_HILOS", "3");
    let resultado = ejecutar_con_limite(&mut comando, limite);
    let _ = fs::remove_file(&archivo);
    resultado
}

/// Compila un programa de Culebra hasta el ejecutable, sin correrlo. Sirve para revisar
/// que el Rust generado compile aunque el programa pudiera no terminar nunca.
pub fn compilar_culebra(fuente: &str, nombre: &str) -> Output {
    let carpeta = env::temp_dir().join(format!("culebra-compilar-{}", std::process::id()));
    fs::create_dir_all(&carpeta).expect("no pude crear la carpeta temporal");
    let archivo = carpeta.join(nombre);
    let ejecutable = carpeta.join(format!("programa{}", env::consts::EXE_SUFFIX));
    fs::write(&archivo, fuente).expect("no pude escribir el programa");
    let salida = Command::new(env!("CARGO_BIN_EXE_culebra"))
        .arg("compilar")
        .arg(&archivo)
        .arg("-o")
        .arg(&ejecutable)
        .output()
        .expect("no pude lanzar culebra");
    let _ = fs::remove_file(&archivo);
    let _ = fs::remove_file(&ejecutable);
    salida
}

/// El intérprete de Python para las pruebas diferenciales, si hay uno. Con
/// `CULEBRA_EXIGIR_PYTHON` (como en CI), su ausencia es un error en lugar de un aviso.
pub fn python() -> Option<String> {
    for candidato in ["python3", "python"] {
        let salida = Command::new(candidato)
            .args(["-c", "import sys; print(sys.version_info >= (3, 8))"])
            .output();
        if let Ok(salida) = salida
            && String::from_utf8_lossy(&salida.stdout).trim() == "True"
        {
            return Some(candidato.to_string());
        }
    }
    assert!(
        env::var("CULEBRA_EXIGIR_PYTHON").is_err(),
        "no encontré Python 3.8 o posterior y CULEBRA_EXIGIR_PYTHON pide que exista"
    );
    eprintln!("aviso: no encontré Python 3.8 o posterior; se omiten las pruebas diferenciales");
    None
}

/// Lo que hizo un programa: su salida, sus errores y si terminó con error de ejecución.
#[derive(Debug, PartialEq)]
pub struct Resultado {
    pub salida: String,
    pub errores: String,
    pub exito: bool,
}

impl Resultado {
    pub fn de(salida: &Output) -> Self {
        // Windows escribe fin de línea \r\n; para comparar, todo se lleva a \n.
        let limpiar = |bytes: &[u8]| String::from_utf8_lossy(bytes).replace("\r\n", "\n");
        Resultado {
            salida: limpiar(&salida.stdout),
            errores: limpiar(&salida.stderr),
            exito: salida.status.success(),
        }
    }
}

/// Traduce un programa a Python y lo ejecuta. `None` si no terminó a tiempo.
pub fn correr_en_python(
    python: &str,
    fuente: &str,
    nombre: &str,
    limite: Duration,
) -> Option<Output> {
    let carpeta = env::temp_dir().join(format!("culebra-python-{}", std::process::id()));
    fs::create_dir_all(&carpeta).expect("no pude crear la carpeta temporal");
    let archivo = carpeta.join(nombre);
    fs::write(&archivo, fuente).expect("no pude escribir el programa");
    let traduccion = Command::new(env!("CARGO_BIN_EXE_culebra"))
        .args(["traducir", "--a", "python"])
        .arg(&archivo)
        .output()
        .expect("no pude lanzar culebra");
    assert!(
        traduccion.status.success(),
        "Culebra no pudo traducir {nombre} a Python:\n{}",
        String::from_utf8_lossy(&traduccion.stderr)
    );
    let programa = archivo.with_extension("py");
    fs::write(&programa, &traduccion.stdout).expect("no pude escribir el Python");
    let mut comando = Command::new(python);
    comando
        .arg(&programa)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");
    let resultado = ejecutar_con_limite(&mut comando, limite);
    let _ = fs::remove_file(&archivo);
    let _ = fs::remove_file(&programa);
    resultado
}
