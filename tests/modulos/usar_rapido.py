# Importa el módulo rapido.clb, compilado con: culebra compilar --para python rapido.clb
import sys

sys.path.insert(0, sys.argv[1])
import rapido

print(rapido.suma_cuadrados([1.0, 2.5, 3]))
print(rapido.contar_palabras("El perro y el gato y el ratón"))
print(rapido.primos_hasta(30))
print(rapido.buscar(["uno", "dos"], "dos"), rapido.buscar([], "tres"))
print(rapido.saludar("Ana", 3))
print(hasattr(rapido, "origen"))
try:
    rapido.dividir(1, 0)
except RuntimeError as error:
    print("RuntimeError:", error)
try:
    rapido.suma_cuadrados("hola")
except TypeError as error:
    print("TypeError:", error)
