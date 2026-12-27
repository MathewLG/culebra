# Cambios

Todos los cambios que se notan al usar Culebra. El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y las versiones siguen el [versionado semántico](https://semver.org/lang/es/): antes de la 1.0, una versión menor podía romper compatibilidad; desde la 1.0, solo una versión mayor puede hacerlo.

## Sin publicar

### Corregido

- `separar()` y `recortar()` usan los mismos espacios que Python, que incluyen los separadores de control `\x1c` a `\x1f`. Antes, `"a\x1cb".separar()` daba una sola palabra en lugar de dos.
- `imprimir` evalúa todos sus argumentos antes de mostrarlos, como Python. En `imprimir(lista, sacar_uno(lista))`, la lista se muestra ya cambiada, igual que en la traducción a Python.

### Rendimiento

- `minúsculas`, `mayúsculas` y `separar` son más rápidos con textos casi todos ASCII.
- `d[k] = d.obtener(k, x) + y` y `d[k] += y` buscan la clave una sola vez cuando el resto son literales y variables.
- Nuevo `bancos/conteo.clb`: el conteo de palabras sobre 27 MB de texto que `medir.py` genera con una semilla fija. Pasa de 1.2 a 1.4 veces más rápido que Python.

## [1.0.0]

La primera versión estable. Desde aquí, un programa que compila y corre con una 1.x lo sigue haciendo, con la misma salida, en cualquier 1.y posterior (ver la sección 20 de la especificación).

### Lenguaje

- Métodos en estructuras: `función depositar(yo, monto: Entero):` dentro de la estructura, y `cuenta.depositar(5)`.
- Constantes en el nivel superior: `LIMITE = 100`.
- Tuplas: `(3, "tres")`, `Tupla[Entero, Texto]`, `regresa a, b`, `a, b = b, a`, `para n, letra en pares` y tuplas como clave de un diccionario.
- Funciones como valores: `Función[Entero, Entero]`, funciones con nombre como argumento, anónimas de varios parámetros (`(a, b) => a + b`) que capturan variables que no cambian, y llamadas a funciones guardadas en variables.
- Programas de varios archivos: `importar geometria` trae `geometria.clb`. Sus nombres se usan con o sin el del módulo, y lo que empieza con `_` es privado. Los errores, al compilar y al ejecutar, dicen en qué archivo pasaron.
- `docs/especificacion.md`: la especificación del lenguaje. Sus ejemplos forman la suite de compatibilidad (`tests/especificacion.rs`): se compilan, se ejecutan y se traducen a Python en cada cambio.

### Biblioteca estándar

- Funciones integradas `max`, `min`, `abs`, `suma`, `redondear` y `ordenado`. Una función del programa con el mismo nombre gana.
- Formato en los textos como en Python: `{x:.2f}`, `{n:,}`, `{p:.1%}`, `{t:>10}`, `{n:05d}`, `{x:.3e}`. El compilador revisa el formato y su tipo.
- `es::json` con `json.leer` y `json.escribir`, y la enumeración `Json`. Lee y escribe igual que el módulo json de Python.
- Módulos `es::mate`, `es::tiempo` y `es::azar`. Con la misma semilla, `es::azar` da los mismos números que `random` de Python.

### Herramientas

- `culebra nuevo` crea un proyecto con `culebra.toml`. Dentro de él, las órdenes no necesitan archivo. `[crates]` fija las versiones de los crates y `culebra.lock` guarda las exactas.
- `culebra probar` corre las funciones `prueba_*`, y `afirmar(condición, mensaje)` detiene una prueba que falla.
- `culebra lsp`: servidor del protocolo de lenguaje. Marca los errores mientras escribes (también los de un módulo importado, en su archivo), formatea, salta a la definición, muestra firmas y completa nombres.
- Extensión de Visual Studio Code en `editores/vscode`, con gramática de colores.

### Rendimiento

- Caché de compilación: `culebra correr` no vuelve a llamar a rustc si el programa no cambió.
- Los ciclos que acumulan (`total += valor`, `-=`, `*=`) se reparten entre núcleos y acumulan en orden, con el mismo resultado que en secuencia.
- Textos cortos y diccionarios más rápidos: la unión de textos cortos reserva memoria una sola vez, el índice de una letra es directo en textos ASCII, y los diccionarios usan FxHash.
- Trabajo «Rendimiento» en CI: mide `bancos/` y publica la tabla en el resumen. Nuevo `bancos/palabras.clb`.

### Cambiado

- Llamar a una variable que guarda algo que no es una función (`total()`) sigue siendo un error. Si guarda una función, ahora se llama.

## [0.2.0] - 2026-12-04

### Agregado

- Los errores al ejecutar dicen la línea del programa donde ocurrieron (` --> programa.clb:4`), también en la traducción a Python y dentro de un ciclo repartido entre núcleos.
- `archivo.escribir`, `archivo.agregar`, `archivo.existe` y `archivo.borrar`.
- `leer_línea()`, que da `Opción[Texto]`: `nada` cuando se termina la entrada.
- `sistema.variable(nombre)` y `sistema.salir(código)`.
- `culebra doctor`, que revisa rustc, cargo y Python.
- Licencia MIT o Apache 2.0, guía para contribuir, código de conducta y plantillas de issues.
- Releases con binarios para Linux, macOS y Windows al publicar una etiqueta.

### Cambiado

- El paquete de crates.io se llama `culebra-lang`, porque `culebra` ya estaba tomado. El comando sigue siendo `culebra`.

## [0.1.0] - 2026-12-04

Las fases 0 a 6 del plan original, antes de llevar versiones.

### Agregado

- El lenguaje: Entero, Decimal, Texto, Booleano, listas, diccionarios, estructuras, enumeraciones con datos, `coincidir`, `Opción`, `Resultado` con `?`, comprensiones, textos con expresiones y `ordenar` con clave.
- 35 errores de principiante con mensaje revisado, y avisos para las palabras de Python.
- Traducción a Python con la misma salida.
- Análisis de propiedad: movimientos por último uso, y préstamos de lectura y de escritura dentro de una función y entre funciones.
- Paralelismo automático de ciclos independientes, `para ... en secuencia` y `culebra explicar`.
- Crates de Rust con `usar rust::nombre "versión"`.
- Módulos para Python con `culebra compilar --para python`.
- `culebra formatear`.
- Un compilador de Culebra escrito en Culebra que se compila a sí mismo (`autocompilador/`).
