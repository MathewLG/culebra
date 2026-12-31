"""Mide los benchmarks: cada programa en Culebra (compilado), en Python y, si existe, en
Rust escrito a mano. Uso, desde la raíz del repositorio:

    cargo build --release
    python3 bancos/medir.py
"""

import os
import random
import subprocess
import sys
import tempfile
import time
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
BANCOS = RAIZ / "bancos"
CULEBRA = RAIZ / "target" / "release" / ("culebra.exe" if os.name == "nt" else "culebra")
REPETICIONES = 3
TEXTO = RAIZ / "target" / "bancos" / "texto.txt"
TAMANO_TEXTO = 27_000_000


def preparar_texto():
    """El texto de conteo.clb: 27 MB de palabras en español inventadas, con frecuencias como
    las de un texto real (pocas palabras muy comunes y muchas raras), mayúsculas y acentos.
    Siempre sale igual, porque usa una semilla fija."""
    if TEXTO.exists() and TEXTO.stat().st_size >= TAMANO_TEXTO:
        return
    azar = random.Random(7)
    silabas = ["la", "de", "que", "el", "en", "lo", "se", "con", "por", "su", "mas", "ca",
               "ba", "lle", "ro", "ta", "no", "si", "mi", "dón", "quí", "jo", "te", "ra"]
    vocabulario = []
    for i in range(30_000):
        palabra = "".join(azar.choice(silabas) for _ in range(1 + i % 4))
        vocabulario.append(palabra.capitalize() if i % 7 == 0 else palabra)
    pesos = [1 / (i + 1) for i in range(len(vocabulario))]
    TEXTO.parent.mkdir(parents=True, exist_ok=True)
    with open(TEXTO, "w", encoding="utf-8") as archivo:
        escrito = 0
        while escrito < TAMANO_TEXTO:
            linea = " ".join(azar.choices(vocabulario, pesos, k=12)) + "\n"
            archivo.write(linea)
            escrito += len(linea.encode("utf-8"))


def medir(comando):
    """El mejor tiempo de varias corridas, y la salida de la última."""
    mejor = float("inf")
    for _ in range(REPETICIONES):
        inicio = time.perf_counter()
        salida = subprocess.run(
            comando, capture_output=True, text=True, check=True, cwd=RAIZ
        ).stdout
        mejor = min(mejor, time.perf_counter() - inicio)
    return mejor, salida


def main():
    if not CULEBRA.exists():
        sys.exit("primero compila Culebra con: cargo build --release")
    preparar_texto()
    carpeta = Path(tempfile.mkdtemp(prefix="culebra-bancos-"))
    sufijo = ".exe" if os.name == "nt" else ""
    print(f"{'programa':<16}{'Culebra':>10}{'Python':>10}{'Rust':>10}{'vs Python':>12}")
    filas = []
    for programa in sorted(BANCOS.glob("*.clb")):
        nombre = programa.stem
        ejecutable = carpeta / (nombre + sufijo)
        subprocess.run([CULEBRA, "compilar", programa, "-o", ejecutable], check=True)
        culebra, salida_culebra = medir([ejecutable])
        python, salida_python = medir([sys.executable, BANCOS / f"{nombre}.py"])
        if salida_culebra != salida_python:
            sys.exit(f"{nombre}: Culebra y Python no imprimen lo mismo")
        rust = ""
        fuente_rust = BANCOS / f"{nombre}.rs"
        if fuente_rust.exists():
            binario = carpeta / (nombre + "_rust" + sufijo)
            subprocess.run(["rustc", "--edition", "2021", "-O", fuente_rust, "-o", binario], check=True)
            rust = f"{medir([binario])[0]:.3f}s"
        print(f"{nombre:<16}{culebra:>9.3f}s{python:>9.3f}s{rust:>10}{python / culebra:>11.1f}x")
        filas.append(f"| {nombre} | {culebra:.3f}s | {python:.3f}s | {rust or '—'} | {python / culebra:.1f}x |")
    # En GitHub Actions, la tabla queda en el resumen del trabajo.
    resumen = os.environ.get("GITHUB_STEP_SUMMARY")
    if resumen:
        with open(resumen, "a", encoding="utf-8") as archivo:
            archivo.write(f"## Rendimiento ({os.cpu_count()} núcleos)\n\n")
            archivo.write("| programa | Culebra | Python | Rust | vs Python |\n|---|---|---|---|---|\n")
            archivo.write("\n".join(filas) + "\n")


if __name__ == "__main__":
    main()
