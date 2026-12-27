# Especificación de Culebra

Este documento dice qué significa un programa de Culebra. Si el compilador y este texto no coinciden, uno de los dos tiene un error, y se corrige el que esté mal.

Cada ejemplo que trae su salida es una prueba. `tests/especificacion.rs` lo compila, lo ejecuta, lo traduce a Python y revisa que los tres resultados coincidan con lo escrito aquí. Los ejemplos que muestran un error revisan la primera línea del mensaje. Juntos forman la suite de compatibilidad: un cambio que rompa uno de ellos rompe programas que ya funcionaban.

Cuando este documento no dice algo sobre un cálculo, manda Python: un programa de Culebra imprime lo mismo que su traducción a Python.

## 1. Archivos, líneas y sangría

Un programa es un archivo de texto en UTF-8 con extensión `.clb`. Las letras con acento se pueden escribir compuestas o con la marca separada; el compilador las junta antes de leer.

Un bloque empieza después de `:` al final de una línea y sigue mientras las líneas tengan más sangría que esa línea. La sangría se hace con espacios; un tabulador es un error. Una línea vacía o con solo un comentario no abre ni cierra bloques, y dentro de paréntesis, corchetes o llaves una expresión puede seguir en la línea siguiente.

`#` empieza un comentario que llega al final de la línea.

```culebra
# Un programa mínimo.
función principal():
    total = (1 +
             2)
    imprimir(total)  # muestra 3
```

```salida
3
```

```culebra
función principal():
	imprimir(1)
```

```error
error: la sangría usa un tabulador
```

## 2. Nombres y palabras clave

Un nombre empieza con una letra o `_` y sigue con letras, dígitos o `_`. Las letras pueden llevar acento: `año` y `pingüino` son nombres distintos de `ano` y `pinguino`.

Estas palabras están reservadas y no se pueden usar como nombre. Las que llevan acento también se aceptan sin él:

`función` `regresa` `si` `sino` `mientras` `para` `en` `romper` `continuar` `estructura` `enumeración` `coincidir` `caso` `nada` `usar` `verdadero` `falso` `y` `o` `no`

`importar` solo es especial al principio de una línea del nivel superior.

```culebra
funcion principal():
    año = 2027
    imprimir(año)
```

```salida
2027
```

## 3. Tipos

| Tipo | Valores | Ejemplo |
|---|---|---|
| `Entero` | enteros de 64 bits con signo | `42`, `1_000`, `-7` |
| `Decimal` | números de punto flotante de 64 bits | `2.5`, `1e3`, `0.1` |
| `Texto` | texto Unicode, sin cambios | `"hola"` |
| `Booleano` | `verdadero` o `falso` | |
| `Lista[T]` | una secuencia que crece | `[1, 2, 3]` |
| `Diccionario[K, V]` | pares clave–valor que recuerdan el orden de inserción | `{"a": 1}` |
| `Tupla[A, B, ...]` | valores fijos de tipos distintos | `(1, "uno")` |
| `Opción[T]` | `algo(x)` o `nada` | |
| `Resultado[T, E]` | `ok(x)` o `error(e)` | |
| `Función[A, ..., R]` | una función que recibe `A, ...` y regresa `R` | `x => x * 2` |

A estos se suman las estructuras y enumeraciones que define el programa.

Toda variable tiene un tipo fijo, el de su primer valor. Un `Entero` se convierte solo en `Decimal` cuando se mezcla con uno o cuando se guarda donde se espera uno; ninguna otra conversión es implícita.

Las listas, los diccionarios y las estructuras se comparten: después de `b = a`, un cambio hecho a través de `b` se ve en `a`, como en Python. Los números, los textos, los Booleanos y las tuplas no se pueden cambiar, así que compartirlos no se nota.

```culebra
función principal():
    a = [1, 2]
    b = a
    b.agregar(3)
    imprimir(a)
    x = 1
    x = x + 0.5
```

```error
error: la variable 'x' es Entero y le quieres guardar un Decimal
```

## 4. Literales

- **Enteros:** dígitos, con `_` opcional entre ellos: `1_000_000`. Un literal que no cabe en 64 bits es un error.
- **Decimales:** con punto o con exponente: `2.5`, `1e3`, `2.5e-3`.
- **Textos:** entre comillas dobles. Los escapes son `\n`, `\t`, `\"` y `\\`. Una expresión entre llaves se inserta en el texto: `"tengo {edad} años"`. Después de dos puntos va un formato como los de Python: `"{precio:.2f}"`. `{{` y `}}` escriben una llave.

```culebra
función principal():
    nombre = "Ana"
    precio = 1234.5
    imprimir("{nombre} paga {precio:,.2f} y lleva {{llaves}}")
    imprimir("línea uno\nlínea dos\t¡fin!")
    imprimir(1_000 + 1e3, 2.5e-3)
```

```salida
Ana paga 1,234.50 y lleva {llaves}
línea uno
línea dos	¡fin!
2000.0 0.0025
```

## 5. Expresiones

De menor a mayor precedencia:

1. `o`
2. `y`
3. `no`
4. comparaciones: `==` `!=` `<` `<=` `>` `>=` `en` `no en`
5. `+` `-`
6. `*` `/` `//` `%`
7. el signo `-`
8. `**`
9. llamadas, `.campo`, `.método(...)`, `[índice]` y `?`

`**` agrupa a la derecha; los demás operadores, a la izquierda. Las comparaciones no se encadenan: `a < b < c` es un error.

La aritmética es la de Python:

- `/` siempre da `Decimal`.
- `//` redondea hacia abajo.
- `%` toma el signo del divisor.
- `**` entre Enteros da un Entero; con un exponente negativo es un error.

Un resultado que no cabe en un `Entero`, una división entre cero o un índice fuera de la lista detienen el programa con un error en español y la línea donde pasó (sección 15).

`y` y `o` evalúan su lado derecho solo si hace falta. Los operandos se evalúan de izquierda a derecha, igual que los argumentos de una llamada.

```culebra
función principal():
    imprimir(7 / 2, 7 // 2, -7 // 2, -7 % 3, 2 ** 10, 2 ** 0.5)
    imprimir(1 + 2 * 3, (1 + 2) * 3, -2 ** 2, 2 ** 3 ** 2)
    imprimir(3 en [1, 2, 3], "ana" no en "mariana", no falso y verdadero)
    imprimir(0.1 + 0.2, 1e20 * 10, 1 / 3)
```

```salida
3.5 3 -4 2 1024 1.4142135623730951
7 9 -4 512
verdadero falso verdadero
0.30000000000000004 1e+21 0.3333333333333333
```

```culebra
función principal():
    x = 1
    imprimir(0 < x < 2)
```

```error
error: no se pueden encadenar comparaciones
```

## 6. Variables y asignación

Una variable se crea al asignarla por primera vez y vive hasta el final del bloque donde se creó. `nombre: Tipo = valor` escribe el tipo, lo que hace falta cuando el valor no lo dice, como `nada` o `[]`.

`+=`, `-=`, `*=`, `/=`, `//=` y `%=` funcionan con variables, elementos y campos.

`a, b = valor` reparte una tupla en variables (sección 9). `_` descarta un elemento.

```culebra
función principal():
    x: Opción[Entero] = nada
    vacia: Lista[Texto] = []
    total = 10
    total += 5
    total //= 4
    a, b = 1, 2
    a, b = b, a
    imprimir(x, vacia, total, a, b)
```

```salida
nada [] 3 2 1
```

## 7. Control de flujo

`si` / `sino si` / `sino`, `mientras`, `para x en ...`, `romper` y `continuar`. Una condición tiene que ser `Booleano`: no hay valores que cuenten como verdaderos.

`para` recorre:

- un `rango(fin)`, `rango(inicio, fin)` o `rango(inicio, fin, paso)`, como en Python;
- una lista;
- las letras de un texto;
- las claves de un diccionario, o sus claves y valores con dos variables;
- una lista de tuplas, con una variable por elemento.

Si el cuerpo agrega elementos a la lista que se recorre, el ciclo también los recorre.

Un `para` sobre un rango cuyas vueltas no dependen unas de otras se puede repartir entre los núcleos del procesador; el resultado es el mismo. `para i en rango(n) en secuencia:` lo impide.

```culebra
función principal():
    para i en rango(10, 0, -3):
        si i == 4:
            continuar
        imprimir(i)
    edades = {"ana": 31, "luis": 28}
    para nombre, edad en edades:
        imprimir(nombre, edad)
    n = 0
    mientras verdadero:
        n += 1
        si n > 2:
            romper
    imprimir(n)
```

```salida
10
7
1
ana 31
luis 28
3
```

## 8. Funciones

```
función nombre(parámetro: Tipo, ...) -> TipoQueRegresa:
```

Sin `->`, la función no regresa nada. Si regresa algo, cada camino del cuerpo debe terminar en `regresa`. El programa empieza en `función principal():`, que no recibe nada ni regresa nada.

Una función puede llamar a otra definida más abajo y a sí misma. Los argumentos van en orden o con nombre (`area(alto = 2, ancho = 3)`); se evalúan en el orden en que se escribieron.

Los parámetros se reciben compartidos, como en Python: una lista que la función cambia queda cambiada afuera.

```culebra
función area(ancho: Decimal, alto: Decimal) -> Decimal:
    regresa ancho * alto

función factorial(n: Entero) -> Entero:
    si n <= 1:
        regresa 1
    regresa n * factorial(n - 1)

función vaciar(lista: Lista[Entero]):
    lista.limpiar()

función principal():
    imprimir(area(alto = 2, ancho = 3), factorial(20))
    numeros = [1, 2]
    vaciar(numeros)
    imprimir(numeros)
```

```salida
6.0 2432902008176640000
[]
```

## 9. Tuplas

`(a, b)` crea una tupla; `(a,)` una de un elemento. Después de `=` y de `regresa` no hacen falta los paréntesis. El índice de una tupla se escribe con un número fijo, porque cada elemento puede tener otro tipo; `t[-1]` es el último.

Las tuplas se comparan y se ordenan elemento por elemento. Una tupla de `Entero`, `Texto` o `Booleano` puede ser clave de un diccionario.

```culebra
función dividir(a: Entero, b: Entero) -> Tupla[Entero, Entero]:
    regresa a // b, a % b

función principal():
    c, r = dividir(17, 5)
    par = (3, "tres")
    imprimir(c, r, par, par[-1], (1,))
    pares = [(2, "b"), (1, "z"), (2, "a")]
    pares.ordenar()
    imprimir(pares)
    tablero = {(0, 0): "X"}
    imprimir(tablero[(0, 0)])
```

```salida
3 2 (3, 'tres') tres (1,)
[(1, 'z'), (2, 'a'), (2, 'b')]
X
```

## 10. Estructuras y métodos

Una estructura tiene campos con tipo y se crea como una llamada, en orden o con nombre. Una `función` escrita dentro de la estructura es un método: su primer parámetro se llama `yo`, no lleva tipo y es el valor con el que se llama.

```culebra
estructura Cuenta:
    titular: Texto
    saldo: Entero

    función depositar(yo, monto: Entero):
        yo.saldo += monto

    función resumen(yo) -> Texto:
        regresa "{yo.titular}: {yo.saldo}"

función principal():
    cuenta = Cuenta(saldo = 0, titular = "Ana")
    cuenta.depositar(50)
    imprimir(cuenta.resumen(), cuenta)
```

```salida
Ana: 50 Cuenta(titular='Ana', saldo=50)
```

## 11. Enumeraciones y coincidir

Una enumeración tiene variantes, que pueden llevar datos. `coincidir` elige el caso según el valor. Sobre una enumeración, una `Opción` o un `Resultado`, los casos tienen que cubrir todas las variantes o terminar con `caso _:`. Un caso que nunca se alcanza es un error.

```culebra
enumeración Forma:
    Circulo(radio: Decimal)
    Rectangulo(ancho: Decimal, alto: Decimal)
    Punto

función area(forma: Forma) -> Decimal:
    coincidir forma:
        caso Circulo(r):
            regresa 3.0 * r * r
        caso Rectangulo(a, b):
            regresa a * b
        caso Punto:
            regresa 0.0

función principal():
    imprimir(area(Forma.Circulo(2.0)), area(Forma.Rectangulo(2.0, 3.0)), area(Forma.Punto))
    coincidir 7:
        caso 1:
            imprimir("uno")
        caso _:
            imprimir("otro")
```

```salida
12.0 6.0 0.0
otro
```

## 12. Opción, Resultado y `?`

`Opción[T]` es `algo(x)` o `nada`; `Resultado[T, E]` es `ok(x)` o `error(e)`. Sus métodos son `es_algo`, `es_nada`, `es_ok`, `es_error`, `valor` (que detiene el programa si no hay valor) y `valor_o(otro)`.

`valor?` dentro de una función que regresa un `Resultado` con el mismo tipo de error: si `valor` es un error, la función lo regresa en ese momento; si no, da el dato. Con `Opción`, igual con `nada`.

```culebra
función mitad(n: Entero) -> Resultado[Entero, Texto]:
    si n % 2 == 0:
        regresa ok(n // 2)
    regresa error("{n} es impar")

función cuarto(n: Entero) -> Resultado[Entero, Texto]:
    m = mitad(n)?
    regresa mitad(m)

función principal():
    imprimir(cuarto(12), cuarto(6), cuarto(6).valor_o(-1))
    buscado: Opción[Entero] = nada
    imprimir(buscado.es_nada(), algo(3).valor())
```

```salida
ok(3) error('3 es impar') -1
verdadero 3
```

## 13. Colecciones

**Listas:** `l[i]` (negativos desde el final), `longitud(l)`, `x en l`, y los métodos `agregar`, `sacar`, `insertar`, `ordenar`, `invertir`, `limpiar`, `copiar`, `posicion`, `contar` y `tomar`. `ordenar(por = clave, descendente = verdadero)` ordena por una clave y es estable.

**Comprensiones:** `[expresión para x en colección si condición]`.

**Diccionarios:** `d[clave]`, `clave en d`, y los métodos `obtener`, `claves`, `valores`, `quitar`, `limpiar` y `copiar`. Recuerdan el orden en que se agregaron las claves.

**Textos:** `t[i]`, `longitud(t)`, `parte en t`, y los métodos `minúsculas`, `mayúsculas`, `recortar`, `separar`, `reemplazar`, `empieza_con`, `termina_con`, `buscar`, `contar` y `unir`.

```culebra
función principal():
    palabras = ["pera", "uva", "manzana"]
    palabras.ordenar(por = p => longitud(p), descendente = verdadero)
    imprimir(palabras, palabras[-1], [n * n para n en rango(6) si n % 2 == 0])
    conteo = Diccionario[Texto, Entero]()
    para letra en "banana":
        conteo[letra] = conteo.obtener(letra, 0) + 1
    imprimir(conteo, conteo.claves())
    imprimir(", ".unir("a b c".separar(" ")), "Hola".mayúsculas())
```

```salida
['manzana', 'pera', 'uva'] uva [0, 4, 16]
{'b': 1, 'a': 3, 'n': 2} ['b', 'a', 'n']
a, b, c HOLA
```

## 14. Funciones como valores

Una función del programa se usa como valor por su nombre. Una función anónima se escribe `x => expresión`, `(a, b) => expresión` o `() => expresión`, en un lugar donde se espera una `Función`, que da el tipo de sus parámetros.

Una función anónima copia al crearse las variables de afuera que usa. Para que eso coincida con Python, donde la función lee la variable cuando corre, solo puede usar variables que nunca cambian: parámetros que no se reasignan y variables asignadas una sola vez en el nivel principal de la función. Una lista capturada se comparte, así que sus cambios sí se ven.

Una función no se puede imprimir ni comparar, ni ser campo de una estructura.

```culebra
función doble(x: Entero) -> Entero:
    regresa x * 2

función aplicar(f: Función[Entero, Entero], x: Entero) -> Entero:
    regresa f(x)

función sumador(n: Entero) -> Función[Entero, Entero]:
    regresa x => x + n

función principal():
    mas3 = sumador(3)
    imprimir(aplicar(doble, 5), aplicar(x => x - 1, 5), mas3(10))
    lista = [1, 2]
    contar: Función[Entero] = () => longitud(lista)
    lista.agregar(3)
    imprimir(contar())
```

```salida
10 4 13
3
```

```culebra
función principal():
    n = 1
    f: Función[Entero] = () => n
    n = 2
    imprimir(f())
```

```error
error: la función anónima no puede usar 'n' porque esa variable cambia
```

## 15. Errores al ejecutar

Estos errores detienen el programa con código de salida 101, un mensaje en español y la ubicación en el archivo `.clb`:

- un `Entero` que se desborda;
- una división o un residuo entre cero;
- un índice fuera de una lista o de un texto;
- una clave que no está en un diccionario;
- `valor()` de un `nada` o de un `error`;
- `afirmar` con una condición falsa.

Lo que el programa imprimió antes se conserva.

```culebra
función principal():
    imprimir("antes")
    lista = [1, 2, 3]
    imprimir(lista[3])
```

```salida
antes
```

```ejecucion
error al ejecutar el programa: el índice 3 está fuera de la lista, que tiene 3 elementos
```

## 16. Constantes

`NOMBRE = valor` fuera de las funciones define una constante. El nombre va en mayúsculas, y el valor se forma con números, textos, Booleanos, operaciones entre ellos y constantes definidas arriba. Una constante no se puede reasignar.

```culebra
ANCHO = 8
AREA = ANCHO * ANCHO
TITULO = "Tablero de {ANCHO}x{ANCHO}"

función principal():
    imprimir(TITULO, AREA)
```

```salida
Tablero de 8x8 64
```

## 17. Módulos y proyectos

`importar geometria` trae `geometria.clb` de la misma carpeta. Sus funciones, tipos y constantes se usan con el nombre del módulo (`geometria.area(...)`) o sin él. Un nombre que empieza con `_` es privado del archivo donde se define. Todos los archivos forman un solo programa, así que dos no pueden definir el mismo nombre. Un módulo no tiene `principal`.

Un proyecto es una carpeta con `culebra.toml` y `src/principal.clb`; `culebra nuevo` lo crea. La sección `[crates]` del manifiesto fija la versión de cada crate de Rust.

## 18. Biblioteca estándar

**Siempre disponibles:**

- `imprimir`
- conversiones: `texto`, `entero`, `decimal`
- `longitud`, `rango`
- `algo`, `ok`, `error`
- `leer_línea`
- `max`, `min`, `abs`, `suma`, `redondear`, `ordenado`
- `afirmar`

`redondear` redondea un empate al par, como Python.

**Con `usar`:**

- `es::mate`: `raíz`, `piso`, `techo`, `seno`, `coseno`, `tangente`, `exp`, `log`, `log10`, `PI` y `E`.
- `es::tiempo`: `ahora`, `reloj` y `dormir`.
- `es::azar`: `semilla`, `entero`, `decimal`, `elegir` y `barajar`. Con la misma semilla da los mismos números que el módulo `random` de Python.
- `es::archivo`: `leer`, `líneas`, `escribir`, `agregar`, `existe` y `borrar`.
- `es::sistema`: `argumentos`, `variable` y `salir`.
- `es::json`: `leer` y `escribir`, con la enumeración `Json`.

```culebra
usar es::mate
usar es::azar

función principal():
    azar.semilla(42)
    imprimir(mate.raíz(16.0), mate.piso(-2.5), redondear(2.5), redondear(3.14159, 2))
    imprimir(azar.entero(1, 100), max([3, 9, 2]), ordenado(["b", "a"]))
```

```salida
4.0 -3 2 3.14
82 9 ['a', 'b']
```

## 19. Cómo se muestra un valor

`imprimir` separa sus argumentos con un espacio y termina con un salto de línea. Como en Python, primero evalúa todos los argumentos y después los muestra: si uno cambia una lista que va antes, la lista se muestra ya cambiada.

- Un `Decimal` se muestra como en Python: `2.0`, `0.1`, `1e+20`, `inf`.
- `verdadero` y `falso` se escriben así.
- Dentro de una lista, una tupla, un diccionario o una estructura, los textos llevan comillas como en el `repr` de Python.

```culebra
estructura Punto:
    x: Decimal
    nombre: Texto

función principal():
    imprimir(2.0, 1e20, verdadero, "texto", ("a", 1.5, falso), Punto(1.0, "p"), algo("x"))
```

```salida
2.0 1e+20 verdadero texto ('a', 1.5, falso) Punto(x=1.0, nombre='p') algo('x')
```

## 20. Compatibilidad

A partir de la versión 1.0:

- **Programas válidos:** un programa que compila y corre con una versión 1.x compila y da la misma salida con cualquier 1.y posterior.
- **Excepciones:** una corrección hace que un programa dé lo que este documento o Python dicen que debía dar, o rechaza un programa que se aceptaba por error. Si pasa, se anota en el `CHANGELOG`.
- **Mensajes de error:** pueden mejorar, pero un programa que era un error sigue siéndolo.
- **Lo nuevo:** construcciones y funciones nuevas pueden llegar en versiones 1.x. Lo que hoy es un error puede volverse válido.
