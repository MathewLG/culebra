# Errores de principiante

Los errores que más comete quien empieza a programar, o quien llega desde Python, con el mensaje que da Culebra. Cada uno es una prueba dorada en [`tests/errores`](../tests/errores): si un cambio altera un mensaje, la prueba falla.

1. **Escribir `print` por costumbre de Python** ([`print_de_python.clb`](../tests/errores/print_de_python.clb))  
   no existe la función 'print'  
   *Ayuda:* en Culebra se escribe imprimir(...)
2. **Usar `if` en lugar de `si`** ([`if_de_python.clb`](../tests/errores/if_de_python.clb))  
   'if' no es una palabra de Culebra  
   *Ayuda:* en Culebra se escribe si
3. **Usar `def` en lugar de `función`** ([`def_de_python.clb`](../tests/errores/def_de_python.clb))  
   'def' no es una palabra de Culebra  
   *Ayuda:* en Culebra se escribe función
4. **Usar `True` en lugar de `verdadero`** ([`true_de_python.clb`](../tests/errores/true_de_python.clb))  
   no existe la variable 'True'  
   *Ayuda:* en Culebra se escribe verdadero
5. **Usar `int` como tipo** ([`tipo_de_python.clb`](../tests/errores/tipo_de_python.clb))  
   no conozco el tipo 'int'  
   *Ayuda:* en Culebra se escribe Entero
6. **Usar `append` en lugar de `agregar`** ([`append_de_python.clb`](../tests/errores/append_de_python.clb))  
   Lista[Entero] no tiene el método 'append'  
   *Ayuda:* en Culebra se escribe agregar
7. **Escribir mal una variable** ([`variable_mal_escrita.clb`](../tests/errores/variable_mal_escrita.clb))  
   no existe la variable 'totla'  
   *Ayuda:* ¿quisiste decir 'total'?
8. **Escribir mal una función** ([`funcion_mal_escrita.clb`](../tests/errores/funcion_mal_escrita.clb))  
   no existe la función 'imprmir'  
   *Ayuda:* ¿quisiste decir 'imprimir'?
9. **Escribir mal un método** ([`metodo_mal_escrito.clb`](../tests/errores/metodo_mal_escrito.clb))  
   Lista[Entero] no tiene el método 'agrega'  
   *Ayuda:* ¿quisiste decir 'agregar'?
10. **Llamar a una variable como si fuera función** ([`variable_como_funcion.clb`](../tests/errores/variable_como_funcion.clb))  
   'total' es una variable, no una función  
   *Ayuda:* para usar su valor escribe total, sin paréntesis
11. **Olvidar los dos puntos al abrir un bloque** ([`falta_dos_puntos.clb`](../tests/errores/falta_dos_puntos.clb))  
   esperaba ':' al final del si y encontré el fin de la línea  
   *Ayuda:* la línea que abre un bloque termina en dos puntos, por ejemplo: si x > 0:
12. **Sangrar con tabulador** ([`tabulador.clb`](../tests/errores/tabulador.clb))  
   la sangría usa un tabulador  
   *Ayuda:* usa espacios para la sangría; se recomiendan 4 por nivel
13. **Sangría que no coincide con ningún bloque** ([`sangria_desalineada.clb`](../tests/errores/sangria_desalineada.clb))  
   la sangría no coincide con ningún nivel anterior  
   *Ayuda:* alinea esta línea con el bloque al que pertenece
14. **Escribir código fuera de una función** ([`codigo_fuera_de_funcion.clb`](../tests/errores/codigo_fuera_de_funcion.clb))  
   esperaba una función y encontré el nombre 'imprimir'  
   *Ayuda:* todo el código vive dentro de funciones; el programa empieza en función principal():
15. **Olvidar `función principal()`** ([`sin_principal.clb`](../tests/errores/sin_principal.clb))  
   el programa no tiene función principal  
   *Ayuda:* el programa empieza en función principal(): agrégala
16. **Parámetro sin tipo** ([`parametro_sin_tipo.clb`](../tests/errores/parametro_sin_tipo.clb))  
   al parámetro 'n' le falta su tipo  
   *Ayuda:* escribe su tipo después de dos puntos, por ejemplo n: Entero
17. **Texto sin cerrar** ([`texto_sin_cerrar.clb`](../tests/errores/texto_sin_cerrar.clb))  
   el texto no se cerró  
   *Ayuda:* cierra el texto con comillas dobles: "
18. **Textos con comillas simples** ([`comillas_simples.clb`](../tests/errores/comillas_simples.clb))  
   los textos van entre comillas dobles, no simples  
   *Ayuda:* por ejemplo: "hola"
19. **Pegar un número a una variable (`3x`)** ([`numero_con_letras.clb`](../tests/errores/numero_con_letras.clb))  
   un número no puede llevar letras pegadas  
   *Ayuda:* si querías multiplicar, escribe el operador: 3 * x
20. **Usar `++`** ([`mas_mas.clb`](../tests/errores/mas_mas.clb))  
   Culebra no tiene el operador ++  
   *Ayuda:* para sumar uno escribe: x += 1
21. **Usar `&&` en lugar de `y`** ([`y_con_ampersand.clb`](../tests/errores/y_con_ampersand.clb))  
   no reconozco el carácter '&'  
   *Ayuda:* para unir condiciones usa la palabra y
22. **Escribir `=` en una condición** ([`asignar_en_condicion.clb`](../tests/errores/asignar_en_condicion.clb))  
   una condición no puede asignar  
   *Ayuda:* para comparar usa ==, no =
23. **Encadenar comparaciones (`1 < x < 10`)** ([`comparacion_encadenada.clb`](../tests/errores/comparacion_encadenada.clb))  
   no se pueden encadenar comparaciones  
   *Ayuda:* únelas con y, por ejemplo: a < b y b < c
24. **Un `sino` sin `si`** ([`sino_sin_si.clb`](../tests/errores/sino_sin_si.clb))  
   este sino no tiene un si antes  
   *Ayuda:* el sino va justo después del bloque de un si, con la misma sangría
25. **Sumar un texto y un número** ([`texto_mas_numero.clb`](../tests/errores/texto_mas_numero.clb))  
   no puedo usar '+' con Texto y Entero  
   *Ayuda:* para unir un texto con un número, conviértelo con texto(...) o usa llaves: "total: {x}"
26. **Guardar el resultado de `/` en un Entero** ([`division_en_entero.clb`](../tests/errores/division_en_entero.clb))  
   la variable 'mitad' es Entero y le quieres guardar un Decimal  
   *Ayuda:* para guardar un Decimal en un Entero conviértelo con entero(...); para dividir sin decimales usa //
27. **Cambiar el tipo de una variable** ([`cambiar_tipo_de_variable.clb`](../tests/errores/cambiar_tipo_de_variable.clb))  
   la variable 'edad' es Entero y le quieres guardar un Texto  
   *Ayuda:* una variable conserva el tipo con el que se creó; usa otra variable o convierte el valor
28. **`para i en 10` en lugar de `rango(10)`** ([`para_sobre_un_numero.clb`](../tests/errores/para_sobre_un_numero.clb))  
   para recorre un rango, una Lista, un Texto o un Diccionario, y esto es Entero  
   *Ayuda:* para repetir algo n veces usa rango: para i en rango(n):
29. **Usar una variable fuera del bloque donde se creó** ([`variable_fuera_del_bloque.clb`](../tests/errores/variable_fuera_del_bloque.clb))  
   la variable 'mensaje' solo existe dentro del bloque donde se creó  
   *Ayuda:* créala antes del bloque, por ejemplo mensaje = "", y cámbiala dentro
30. **Llamar a una función con argumentos de menos** ([`argumentos_de_menos.clb`](../tests/errores/argumentos_de_menos.clb))  
   'suma' recibe 2 argumentos y le diste 1  
   *Ayuda:* 'suma' recibe: a: Entero, b: Entero
31. **Regresar un valor sin declarar el tipo de la función** ([`regresa_sin_tipo.clb`](../tests/errores/regresa_sin_tipo.clb))  
   esta función no declara que regresa un valor  
   *Ayuda:* agrega el tipo en la firma, por ejemplo: función nombre() -> Entero:
32. **Olvidar `regresa` en un camino** ([`falta_regresa.clb`](../tests/errores/falta_regresa.clb))  
   la función 'signo' no regresa un Entero en todos los caminos  
   *Ayuda:* asegúrate de que cada camino termine con regresa; por ejemplo, agrega un regresa al final
33. **`romper` fuera de un ciclo** ([`romper_fuera_de_ciclo.clb`](../tests/errores/romper_fuera_de_ciclo.clb))  
   romper solo se puede usar dentro de un mientras o un para  
   *Ayuda:* para terminar la función antes usa regresa
34. **Calcular un valor y no usarlo** ([`valor_suelto.clb`](../tests/errores/valor_suelto.clb))  
   este valor no se usa  
   *Ayuda:* para mostrarlo en pantalla, usa imprimir(...); para guardarlo, asígnalo a una variable
35. **Crear una lista vacía sin tipo** ([`lista_vacia_sin_tipo.clb`](../tests/errores/lista_vacia_sin_tipo.clb))  
   no sé de qué tipo es esta lista vacía  
   *Ayuda:* créala con su tipo, por ejemplo: numeros = Lista[Entero]()
