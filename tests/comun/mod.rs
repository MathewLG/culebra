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
    comando.arg("correr").arg(&archivo);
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
