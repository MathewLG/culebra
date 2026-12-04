# La misma cuenta de palabras que palabras.clb.


def palabra(semilla):
    letras = "abcdefghij"
    resultado = ""
    n = semilla
    for _ in range(3 + semilla % 4):
        resultado = resultado + letras[n % 10]
        n = n // 10
    return resultado


def principal():
    conteo = {}
    x = 12345
    for _ in range(400_000):
        x = (x * 1103515245 + 12345) % 2147483648
        clave = palabra(x)
        conteo[clave] = conteo.get(clave, 0) + 1
    frecuentes = [(n, p) for p, n in conteo.items() if n > 60]
    frecuentes.sort()
    print(len(conteo), len(frecuentes))
    print(", ".join(f"{p}={n}" for n, p in frecuentes[:5]))


principal()
