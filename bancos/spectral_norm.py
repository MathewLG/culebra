# spectral-norm, la misma versión en Python para comparar.

def a(i, j):
    return 1.0 / ((i + j) * (i + j + 1) // 2 + i + 1)

def multiplicar_av(v, av, n):
    for i in range(n):
        suma = 0.0
        for j in range(n):
            suma += a(i, j) * v[j]
        av[i] = suma

def multiplicar_atv(v, atv, n):
    for i in range(n):
        suma = 0.0
        for j in range(n):
            suma += a(j, i) * v[j]
        atv[i] = suma

def multiplicar_atav(v, atav, n):
    u = [0.0 for i in range(n)]
    multiplicar_av(v, u, n)
    multiplicar_atv(u, atav, n)

def principal():
    n = 1000
    u = [1.0 for i in range(n)]
    v = [0.0 for i in range(n)]
    for i in range(10):
        multiplicar_atav(u, v, n)
        multiplicar_atav(v, u, n)
    vbv = 0.0
    vv = 0.0
    for i in range(n):
        vbv += u[i] * v[i]
        vv += v[i] * v[i]
    print(vbv / vv)

principal()
