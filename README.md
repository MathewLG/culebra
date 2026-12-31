# Culebra

Un lenguaje de programación en español, con la comodidad de Python, que compila a Rust.

```
función fizzbuzz(n: Entero) -> Texto:
    si n % 15 == 0:
        regresa "FizzBuzz"
    sino si n % 3 == 0:
        regresa "Fizz"
    sino si n % 5 == 0:
        regresa "Buzz"
    sino:
        regresa texto(n)

función principal():
    para i en rango(1, 16):
        imprimir(fizzbuzz(i))
```

```
$ culebra correr fizzbuzz.clb
1
2
Fizz
...
```

Culebra traduce tu programa a Rust y deja que el compilador de Rust lo convierta en un ejecutable nativo. La meta es que el usuario nunca escriba nada sobre la memoria (`&`, `mut`, tiempos de vida): el compilador decide solo cuándo mover, prestar o contar cada valor.

## Estado

La [especificación](docs/especificacion.md) describe el lenguaje completo; cada ejemplo que trae es una prueba. Lo que ya funciona:

- **Tipos:** `Entero` (64 bits), `Decimal`, `Texto` y `Booleano` (`verdadero`, `falso`).
- **Variables:** se crean al asignarlas (`total = 0`) y conservan su tipo. También `+=`, `-=`, `*=`, `/=`, `//=` y `%=`.
- **Funciones** con parámetros y tipo de regreso: `función suma(a: Entero, b: Entero) -> Entero:`.
- **Control:** `si`, `sino si`, `sino`, `mientras`, `para i en rango(...)`, `romper` y `continuar`.
- **Números** como en Python: `1_000`, `2.5`, `1e3`. Un `Decimal` se imprime igual que en Python (`0.1`, `1e+20`, `inf`).
- **Potencias** con `**`, como en Python: `2 ** 10`, `x ** 0.5`. Un exponente negativo con Enteros es un error (en Python daría un Decimal): escribe `decimal(2) ** -1`.
- **Operaciones** como en Python: `/` siempre da `Decimal`, `//` redondea hacia abajo y `%` toma el signo del divisor. Un `Entero` se convierte solo a `Decimal` cuando se mezclan.
- **Textos** con expresiones entre llaves: `"tengo {edad} años"`, y `{{` para una llave literal.
- **Funciones integradas:** `imprimir`, `texto`, `entero`, `decimal`, `longitud`, `rango` y `leer_línea()`, que lee una línea de la entrada y da `nada` cuando se termina.
- **Listas:** `numeros = [3, 1, 2]`, `Lista[Texto]()` para una vacía, `numeros[0]`, `numeros[-1]`, `para n en numeros:`, `x en numeros`, y los métodos `agregar`, `sacar`, `insertar`, `ordenar`, `invertir`, `limpiar`, `copiar`, `posicion` y `contar`.
- **Estructuras** con campos tipados, que se crean como una llamada (`Punto(1, 2)` o `Punto(z = 2, x = 1)`) y se leen y cambian con `p.x`.
- **Métodos en estructuras:** una `función` dentro de la estructura, con `yo` como primer parámetro, se llama con `p.distancia(q)`. Un cambio a `yo.x` se ve afuera, como con `self` en Python.

  ```
  estructura Cuenta:
      saldo: Entero

      función depositar(yo, monto: Entero):
          yo.saldo += monto
  ```
- **Tuplas:** `par = (3, "tres")`, `par[0]`, el tipo `Tupla[Entero, Texto]`, `regresa cociente, residuo` y `c, r = dividir(17, 5)`. `a, b = b, a` intercambia. Una lista de tuplas se recorre con `para n, letra en pares:`, se ordena y sirve como clave de un diccionario (`{(0, 0): "X"}`). El índice va escrito en el programa, porque cada elemento puede tener otro tipo.
- **Funciones como valores:** una función se pasa por su nombre (`aplicar(doble, 5)`), se guarda en una variable o en una lista y se regresa. El tipo es `Función[Entero, Entero]` (los parámetros y al final lo que regresa; `Nada` si no regresa nada). Las anónimas se escriben `x => x * 2`, `(a, b) => a + b` o `() => 0` donde se espera una Función:

  ```
  función sumador(n: Entero) -> Función[Entero, Entero]:
      regresa x => x + n
  ```

  Una anónima copia al crearse las variables de afuera que usa, así que solo puede usar las que no cambian: parámetros que no se reasignan y variables asignadas una sola vez fuera de ciclos y condiciones. Con esa regla da lo mismo que en Python. Una función no se puede imprimir ni comparar, ni ser campo de una estructura.
- **Constantes:** `LIMITE = 100` fuera de las funciones, en mayúsculas. Su valor se calcula con números, textos, Booleanos y otras constantes; no se puede reasignar. De un módulo se leen como `config.LIMITE`.
- **Métodos de Texto:** `minúsculas`, `mayúsculas`, `recortar`, `separar`, `reemplazar`, `empieza_con`, `termina_con`, `buscar`, `contar` y `unir`. También `texto[0]` y `para letra en texto:`.
- **Argumentos con nombre** en funciones y estructuras: `area(alto = 2, ancho = 3)`.
- **Enumeraciones** con datos (`enumeración Forma:` con variantes como `Circulo(radio: Decimal)`), que se crean con `Forma.Circulo(2)` y se revisan con `coincidir`. El compilador avisa si falta un caso o si uno nunca se alcanza.
- **`coincidir`** sobre enumeraciones, `Opción`, `Resultado`, números, textos y Booleanos, con `caso _:` para lo demás.
- **`Opción[T]`** (`algo(x)` o `nada`) y **`Resultado[T, E]`** (`ok(x)` o `error(e)`), con `?` para regresar el error en cuanto aparece, y los métodos `es_algo`, `es_ok`, `valor` y `valor_o`.
- **Variables con tipo escrito**, como en Python: `x: Opción[Entero] = nada`.
- **Diccionarios** que recuerdan el orden de inserción, como en Python: `{"ana": 31}`, `Diccionario[Texto, Entero]()`, `d[clave]`, `clave en d`, `para clave, valor en d:` y los métodos `obtener`, `claves`, `valores`, `quitar`, `limpiar` y `copiar`.
- **Comprensiones de lista:** `[n * n para n en rango(10) si n % 2 == 0]`.
- **Ordenar con clave:** `palabras.ordenar(por = p => longitud(p), descendente = verdadero)`, estable como en Python. También `lista.tomar(n)`.
- **Archivos:** `usar es::archivo` y luego `archivo.leer(ruta)`, `archivo.líneas(ruta)`, `archivo.escribir(ruta, texto)`, `archivo.agregar(ruta, texto)`, `archivo.existe(ruta)` y `archivo.borrar(ruta)`.
- **Sistema:** `usar es::sistema` y luego `sistema.argumentos()`, `sistema.variable(nombre)` (una variable de entorno, como `Opción[Texto]`) y `sistema.salir(código)`.
- **Crates de Rust:** `usar rust::strsim "0.11"`, con las firmas de las funciones que usas debajo; se llaman como `strsim.levenshtein(a, b)`.
- **Paralelismo automático:** un `para i en rango(...)` cuyas vueltas son independientes se reparte entre los núcleos sin que el programa diga nada. `para ... en secuencia:` lo impide.
- **Errores al ejecutar en español, con su línea:** división entre cero, desbordes de `Entero` o un índice fuera de la lista detienen el programa con un mensaje claro y la línea donde pasó, en lugar de dar un resultado equivocado:

  ```
  error al ejecutar el programa: una suma dio un resultado que no cabe en un Entero
   --> desborde.clb:4
  ```

Las palabras clave aceptan acento o no (`función` o `funcion`). Como `y`, `o` y `no` son palabras clave, no se pueden usar como nombres de variable.

Como en Python, una lista o una estructura se comparte: después de `b = a`, un cambio en `b` también se ve en `a`. `imprimir` las muestra igual que Python: `[1, 2.5, 'hola']`, `Punto(x=1.0, z=2.0)`.

El hito de la fase 2 se cumple: el programa de conteo de palabras del documento de diseño ([`tests/programas/conteo_de_palabras.clb`](tests/programas/conteo_de_palabras.clb)) compila y da el mismo resultado que su versión en Python.

La fase 3 también se cumple: los errores más comunes de principiante tienen un mensaje revisado y probado, y todos los programas de prueba dan la misma salida traducidos a Python. La fase 4 (propiedad) avanzó: movimientos por último uso, préstamos de lectura dentro y entre funciones, y paralelismo automático.

## Instalación

Culebra necesita [Rust](https://rustup.rs) instalado, porque usa `rustc` para crear el ejecutable. Después, una de estas:

- **Binario publicado:** descarga el de tu sistema en [Releases](https://github.com/MathewLG/culebra/releases) y pon `culebra` en tu `PATH`.
- **Con cargo:** `cargo install culebra-lang` (el nombre `culebra` ya estaba tomado en crates.io; el comando sigue siendo `culebra`).
- **Desde el código:** `cargo install --path .` dentro de este repositorio.

`culebra doctor` revisa que estén rustc, cargo y Python, y dice cómo instalar lo que falte.

## Uso

```
culebra correr programa.clb                 # compila y ejecuta
culebra compilar programa.clb -o programa   # crea un ejecutable
culebra ver-rust programa.clb               # muestra el Rust generado
culebra traducir --a python programa.clb    # lo traduce a Python
culebra estadisticas programa.clb           # cuántas lecturas se mueven, se prestan o se cuentan
culebra explicar programa.clb               # qué ciclos se reparten entre núcleos y por qué
culebra compilar --para python modulo.clb   # un módulo que se importa desde Python
culebra formatear programa.clb              # lo deja en la forma canónica
```

`formatear` usa sangría de 4 espacios, un espacio alrededor de los operadores, `función` con acento y una línea en blanco antes de cada definición. Conserva los comentarios y los saltos de línea dentro de una lista larga. Antes de escribir revisa que el programa siga diciendo exactamente lo mismo; si no, no toca el archivo. `culebra formatear --revisar` solo avisa, para usarlo en integración continua.

`traducir --a python` genera Python legible que imprime exactamente lo mismo que el programa compilado, incluidos los errores al ejecutar: los desbordes de `Entero` se imitan aunque Python no tenga límite para los enteros. Sirve como salida de emergencia, y el compilador lo usa para probarse a sí mismo.

Los archivos de Culebra usan la extensión `.clb`.

## Rendimiento

El mismo programa en Culebra y en Python, con la misma salida, medido con [`bancos/medir.py`](bancos/medir.py):

| Programa | Culebra | Python | Rust a mano | Contra Python |
|---|---|---|---|---|
| [spectral-norm](bancos/spectral_norm.clb) (n = 1000) | 0.049 s | 4.48 s | 0.062 s | 90 veces más rápido |
| [n-body](bancos/nbody.clb) (200,000 pasos) | 0.044 s | 0.64 s | | 14 veces más rápido |
| [conteo de palabras](bancos/conteo.clb) (27 MB) | 0.45 s | 0.65 s | | 1.4 veces más rápido |
| [palabras al azar](bancos/palabras.clb) (400,000 palabras) | 0.12 s | 0.22 s | | 1.8 veces más rápido |

Medido en una máquina de 2 núcleos. Cada cambio que llega a GitHub vuelve a medir los programas de `bancos/` en el trabajo «Rendimiento» de CI, y deja la tabla en su resumen. En spectral-norm, Culebra reparte solo los dos ciclos que multiplican la matriz; con un solo hilo (`CULEBRA_HILOS=1`) tarda 0.068 s. El Rust a mano de la tabla es el de un solo hilo, así que esa comparación favorece a Culebra. n-body no se reparte: cada paso depende del anterior.

En cálculo numérico, Culebra ya cumple la meta del proyecto: al menos 20 veces más rápido que Python y a menos del doble de Rust escrito a mano. Donde abundan los textos y diccionarios, la ventaja es menor. Cada texto nuevo pide memoria, como en Python, aunque los textos cortos se arman con una sola reserva. `minúsculas` y `separar` copian de un golpe los tramos ASCII, y `d[k] = d.obtener(k, 0) + 1` busca la clave una sola vez. En el conteo de palabras, lo que queda es sobre todo pedir y soltar la memoria de cada palabra que da `separar`. `medir.py` prepara el texto de 27 MB del conteo con una semilla fija, así que la cifra se puede repetir.

**Ciclos que acumulan.** Un `para` que termina con `total += valor` (o `-=`, `*=`) también se reparte entre núcleos. Cada hilo calcula los valores de sus vueltas y el hilo principal los acumula en orden. Por eso el resultado es idéntico al de la secuencia, también con `Decimal` (que no se puede reordenar sin cambiar los últimos dígitos) y con un desborde de `Entero`, que sale en la misma vuelta.

**Caché de compilación.** `culebra correr` guarda el ejecutable de cada programa. Si el programa no cambió, la siguiente vez no llama a rustc: en el conteo de palabras, la segunda corrida tarda 7 ms en lugar de 0.6 s. `culebra doctor` dice dónde está el caché; `CULEBRA_SIN_CACHE=1` lo apaga.

**La métrica del proyecto** es qué parte de las lecturas de valores compartidos (textos, listas, estructuras) todavía copia un `Rc`. El análisis de propiedad mueve el valor en su última lectura y lo presta donde solo se lee, también entre funciones: un parámetro que la función solo lee o modifica por dentro (`p.x += 1`, `lista[i] = v`) se recibe como `&T`, y la lista que recorre un `para` se presta durante todo el ciclo. En todos los programas de prueba, **2.5%** de las lecturas se cuentan con `Rc`: de 394 lecturas, 25 se mueven, 359 se prestan y 10 se cuentan. La meta era bajar de 5%. Las que quedan son, sobre todo, alias que Python también comparte (`b = a`) y valores que se guardan dentro de otro. `culebra estadisticas programa.clb` da la cifra para un programa.

## Proyectos, módulos y pruebas

`culebra nuevo saludo` crea un proyecto:

```
saludo/
  culebra.toml          # nombre, versión, edición y versiones de los crates
  src/principal.clb
```

Dentro de la carpeta, `culebra correr`, `culebra compilar` y `culebra probar` no necesitan el nombre del archivo.

**Módulos:** `importar geometria` trae `geometria.clb` de la misma carpeta. Sus funciones y tipos se usan con el nombre del módulo (`geometria.distancia(p, q)`, `geometria.Punto(0, 0)`) o sin él. Lo que empieza con `_` es privado del archivo que lo define. Un error al ejecutar dice en qué archivo pasó:

```
error al ejecutar el programa: división entre cero
 --> geometria.clb:12
```

**Pruebas:** `culebra probar` corre cada función `prueba_*` y usa `afirmar(condición)` o `afirmar(condición, "mensaje")`:

```
función prueba_promedio():
    afirmar(promedio([2.0, 4.0]) == 3.0)
```

```
bien    prueba_promedio
FALLÓ   prueba_vacio: la afirmación falló: el promedio de nada es cero
         --> principal.clb:13

2 pruebas: 1 bien, 1 falló
```

**Crates en el manifiesto:** la sección `[crates]` de `culebra.toml` fija la versión de cada crate, y `usar rust::strsim` sin versión toma la de ahí. Las versiones exactas que elige cargo quedan en `culebra.lock`, para que el proyecto se construya igual en otra máquina.

## Editor

`editores/vscode` tiene la extensión de Visual Studio Code: colores para `.clb` y, a través de `culebra lsp`, los errores marcados mientras escribes, formato, ir a la definición (también en otro archivo), la firma al pasar el cursor y completado. Cómo instalarla está en [su README](editores/vscode/README.md).

`culebra lsp` habla el protocolo de lenguaje (LSP) por la entrada y salida estándar, así que también sirve en Neovim, Helix, Zed o cualquier editor que lo soporte: configúralo para archivos `*.clb` con la orden `culebra lsp`.

## Biblioteca estándar

Todo lo de esta sección da la misma salida compilado y traducido a Python.

**Funciones integradas:** `max` y `min` (de una lista o de varios valores del mismo tipo), `abs`, `suma` (de una lista de números), `redondear(x)` y `redondear(x, dígitos)` (al par más cercano en los empates, como `round` de Python), `ordenado(lista)` (una lista nueva) y `leer_línea()`. Si tu programa define una función con el mismo nombre, gana la tuya.

**Formato en los textos**, con el mismo mini lenguaje de Python:

```
imprimir("{precio:.2f}")        # 3.14
imprimir("{poblacion:,}")       # 1,234,567
imprimir("{avance:.1%}")        # 25.6%
imprimir("{nombre:>10}|{n:05d}")
```

**Módulos:**

| Módulo | Funciones |
|---|---|
| `es::archivo` | `leer`, `líneas`, `escribir`, `agregar`, `existe`, `borrar` |
| `es::sistema` | `argumentos`, `variable`, `salir` |
| `es::mate` | `raíz`, `piso`, `techo`, `seno`, `coseno`, `tangente`, `exp`, `log`, `log10`, `PI`, `E` |
| `es::tiempo` | `ahora`, `reloj`, `dormir` |
| `es::azar` | `semilla`, `entero`, `decimal`, `elegir`, `barajar` |
| `es::json` | `leer` (da `Resultado[Json, Texto]`), `escribir` |

`usar es::json` trae la enumeración `Json` (`Nulo`, `Booleano`, `Numero`, `Texto`, `Lista`, `Objeto`), que se revisa con `coincidir`:

```
coincidir json.leer(texto):
    caso ok(valor):
        coincidir valor:
            caso Json.Objeto(campos):
                imprimir(json.escribir(campos["nombre"]))
            caso _:
                imprimir("no es un objeto")
    caso error(mensaje):
        imprimir(mensaje)
```

`es::azar` usa el mismo generador que Python (Mersenne Twister): con la misma `azar.semilla(n)`, un programa saca los mismos números compilado y en Python.

## Crates de Rust

Un programa puede usar cualquier crate de [crates.io](https://crates.io). Culebra no puede leer los tipos de un crate, así que escribes debajo del `usar` la firma de cada función que vas a llamar, con tipos de Culebra:

```
usar rust::strsim "0.11"
    función levenshtein(a: Texto, b: Texto) -> Entero
    función jaro_winkler(a: Texto, b: Texto) -> Decimal

función principal():
    imprimir(strsim.levenshtein("gato", "pato"))
```

Los nombres del crate se usan tal cual, en inglés. En la frontera pasan `Entero`, `Decimal`, `Texto` y `Booleano`: un `Texto` llega como `&str`, y un `Entero` se convierte al entero que pida la función (`usize`, `u32`...). Si no cabe, por ejemplo un negativo donde va un `usize`, el programa se detiene con un error en español. La versión es opcional; sin ella, cargo usa la más reciente.

Un programa con crates se construye con cargo, que los descarga la primera vez; la carpeta del proyecto se conserva para que la siguiente compilación sea rápida. Si una firma no coincide con la del crate, el error lo dice y muestra el de Rust. Estos programas no se pueden traducir a Python.

## Módulos para Python

`culebra compilar --para python rapido.clb` crea `rapido.so` (`rapido.pyd` en Windows), un módulo nativo que Python importa como cualquier otro:

```python
import rapido
print(rapido.primos_hasta(30))
```

Cada función del archivo se exporta con su nombre en español, siempre que sus tipos tengan equivalente en Python: `Entero`, `Decimal`, `Texto`, `Booleano`, `Lista`, `Diccionario` y `Opción` (que llega como el valor o `None`). Las demás se quedan fuera con un aviso. Un módulo no necesita `función principal`.

Las listas y los diccionarios se copian al cruzar la frontera: si la función cambia una lista que recibió, Python no ve el cambio. Un error al ejecutar llega a Python como `RuntimeError` con el mensaje en español, y un argumento del tipo equivocado como `TypeError`.

El módulo se construye con cargo y [PyO3](https://pyo3.rs), con la ABI estable de Python: sirve en Python 3.8 y posteriores. La primera compilación descarga PyO3.

## Paralelismo automático

Un ciclo se reparte entre los núcleos cuando el compilador demuestra que sus vueltas no dependen unas de otras:

```
función multiplicar(v: Lista[Decimal], resultado: Lista[Decimal], n: Entero):
    para i en rango(n):
        suma = 0.0
        para j en rango(n):
            suma += a(i, j) * v[j]
        resultado[i] = suma
```

La regla: cada vuelta calcula con números y listas de números que el ciclo no cambia, llama solo a funciones que calculan con números, y termina guardando su resultado en su propio elemento, `resultado[i]`. Los resultados se escriben en orden, así que la salida es la misma que en secuencia, y la misma que en Python. Si una vuelta falla, sale el error de la primera vuelta que falló, igual que en secuencia.

Un ciclo va en secuencia si una vuelta usa lo que calculó la anterior, si imprime, si lee la lista que escribe, o si hace tan poco trabajo que repartirlo costaría más. Al correr, también va en secuencia si hay un solo núcleo o si la lista escrita es la misma que una leída. `culebra explicar programa.clb` dice, ciclo por ciclo, si se reparte y por qué no:

```
línea 7 (multiplicar_av): se reparte entre los núcleos
línea 29 (principal): va en secuencia porque la última sentencia no guarda el resultado de la vuelta en lista[i]
```

El reparto usa los hilos de la biblioteca estándar de Rust, sin dependencias. `CULEBRA_HILOS` fija cuántos hilos usa un programa compilado.

## Culebra escrita en Culebra

[`autocompilador/culebra.clb`](autocompilador/culebra.clb) es un compilador de Culebra escrito en Culebra: unas 900 líneas con su análisis léxico, su análisis sintáctico y su generador de Rust. Compila el subconjunto del lenguaje con el que está escrito él mismo: funciones, estructuras, listas, diccionarios, textos con expresiones, `si`, `mientras`, `para` y los métodos más comunes.

Se compila a sí mismo en tres pasos:

```
culebra compilar autocompilador/culebra.clb -o etapa0     # el compilador principal
./etapa0 autocompilador/culebra.clb autocompilador/apoyo.rs > etapa1.rs
rustc --edition 2021 etapa1.rs -o etapa1
./etapa1 autocompilador/culebra.clb autocompilador/apoyo.rs > etapa2.rs   # idéntico a etapa1.rs
```

`etapa2.rs` sale idéntico a `etapa1.rs`: el compilador escrito en Culebra, compilado por sí mismo, se reproduce byte por byte. Además, la etapa 1 compila 27 de los programas de prueba, y cada uno da la misma salida y los mismos errores que con el compilador principal.

El autocompilador no revisa tipos ni da los errores en español del compilador principal: confía en que el programa ya pasó por él. En lugar de deducir los tipos, genera llamadas a rasgos genéricos de [`autocompilador/apoyo.rs`](autocompilador/apoyo.rs) y deja que Rust los deduzca. Tampoco hace el análisis de propiedad: copia cada valor compartido.

## Errores en español

Cada error dice qué pasó, dónde y qué hacer:

```
error: el texto no se cerró
 --> roto.clb:2:14
  |
2 |     imprimir("hola
  |              ^
  = ayuda: cierra el texto con comillas dobles: "
```

Si escribes como en Python, Culebra te dice cómo se escribe aquí, y si te equivocas al escribir un nombre, te sugiere el parecido:

```
error: no existe la variable 'totla'
 --> cuenta.clb:4:14
  |
4 |     imprimir(totla)
  |              ^
  = ayuda: ¿quisiste decir 'total'?
```

[`docs/errores-de-principiante.md`](docs/errores-de-principiante.md) reúne los 35 errores más comunes de principiante con el mensaje de cada uno, y cada uno tiene su prueba.

## Cómo está hecho

```
src/
  lexico.rs      texto → tokens (incluye la sangría)
  sintactico.rs  tokens → árbol del programa
  semantico.rs   revisa nombres y tipos; árbol → representación intermedia
  ir.rs          la representación intermedia, con el tipo de cada expresión
  generador.rs   representación intermedia → código Rust
  error.rs       formato de los errores
  sugerencias.rs nombres parecidos y equivalencias de Python para las ayudas
  propiedad.rs   análisis de propiedad: qué lecturas se mueven o se prestan
  python.rs      traducción a Python
  main.rs        la herramienta de línea de comandos
```

## Pruebas

`cargo test` corre todo:

- **Unitarias**, dentro de cada módulo de `src/`.
- **Doradas:** `tests/programas` (cada `.clb` con su `.salida` esperada, y un `.error` si debe fallar al ejecutar) y `tests/errores` (cada `.clb` con el `.error` de compilación que debe mostrar). Para agregar un caso basta con crear los archivos.
- **Programas al azar** (`tests/aleatorios.rs`): genera programas bien tipados, los compila con `rustc` y los ejecuta. Culebra debe aceptarlos, el Rust generado debe compilar y el programa debe terminar.
- **Fuzzing** (`tests/sin_panico.rs`): daña al azar los programas de prueba y revisa que el compilador nunca truene y que el Rust de lo que acepta compile.
- **Diferenciales** (`tests/diferencial.rs` y los programas al azar): cada programa también se traduce a Python, y las dos versiones deben imprimir exactamente lo mismo. Si no coinciden, hay un error en uno de los dos generadores. Necesitan Python 3.8 o posterior; sin Python, se omiten con un aviso.

Las dos últimas usan una semilla para que cualquier falla se pueda repetir:

```
CULEBRA_ALEATORIOS=500 cargo test --test aleatorios     # más programas
CULEBRA_ITERACIONES=100000 cargo test --test sin_panico # más mutaciones
CULEBRA_SEMILLA=42 cargo test --test aleatorios -- --nocapture  # repite un caso y lo muestra
```

Un caso que falla se guarda en `target/casos-fallidos`. En CI, además, se mide la cobertura.

## Contribuir

Las reglas del proyecto y cómo preparar el entorno están en [CONTRIBUTING.md](CONTRIBUTING.md), y los cambios de cada versión en [CHANGELOG.md](CHANGELOG.md). Quien participe acepta el [código de conducta](CODE_OF_CONDUCT.md).

## Licencia

Culebra se publica bajo la licencia MIT o la Apache 2.0, a tu elección ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)), igual que Rust. Los programas que escribes en Culebra, y el código que Culebra genera a partir de ellos, son tuyos.
