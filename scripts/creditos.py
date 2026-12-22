#!/usr/bin/env python3
"""Gera a lista das bibliotecas Rust que vão no executável de um app, para a janela Créditos.

    python creditos.py --pacote utsim-qualidade-app --saida <creditos.json>
    python creditos.py --pacote utsim-qualidade-app --saida <creditos.json> --conferir

Roda na pasta do repositório do app, só com o que o cargo já baixou (sem internet). A lista
vem do `cargo tree` (as dependências normais do pacote no alvo, sem as de compilação, as de
teste e as macros, que não vão no executável) e os dados de cada uma, do pacote dela:
versão, autores, licença, endereço e o texto da licença. As crates do UTSim ficam de fora.

Quando a licença deixa escolher (`MIT OR Apache-2.0`), fica a que tem o texto no pacote (o MIT
primeiro). Um pacote sem o texto leva o texto padrão da licença, marcado como padrão. Licença
ausente ou desconhecida sai como AVISO, para conferir à mão no pacote: nada é adivinhado.

Saída: 0 em dia; 3 com `--conferir` e a lista velha; 1 em erro.
"""

import argparse
import json
import os
import re
import subprocess
import sys

# Os textos padrão: crates/utsim-ui-tema/licencas, ao lado deste script no repositório.
PADRAO = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "..", "crates", "utsim-ui-tema", "licencas"
)

# Como reconhecer cada licença pelo texto (sem diferença de maiúsculas e de espaços).
MARCAS = {
    "MIT": "permission is hereby granted, free of charge, to any person obtaining a copy of this software",
    "Apache-2.0": "terms and conditions for use, reproduction, and distribution",
    "BSD-2-Clause": "redistribution and use in source and binary forms",
    "BSD-3-Clause": "may be used to endorse or promote products",
    "Zlib": "in no event will the authors be held liable",
    "ISC": "permission to use, copy, modify, and/or distribute this software",
    "0BSD": "permission to use, copy, modify, and/or distribute this software",
    "BSL-1.0": "boost software license - version 1.0",
    "MPL-2.0": "mozilla public license version 2.0",
    "Unicode-3.0": "unicode license v3",
    "Unlicense": "this is free and unencumbered software",
    "OFL-1.1": "sil open font license",
    "Ubuntu-font-1.0": "ubuntu font licence version 1.0",
    "CC0-1.0": "cc0 1.0 universal",
}
# A ordem de escolha entre as que têm o texto no pacote, e entre as que não têm (a Apache
# primeiro: o texto dela vale sem a linha de copyright, que o pacote não trouxe).
COM_TEXTO = ["MIT", "Zlib", "ISC", "BSD-2-Clause", "BSD-3-Clause", "Apache-2.0"]
SEM_TEXTO = ["Apache-2.0", "MIT"]
NOMES = re.compile(r"(licen[cs]e|copying|copyright|unlicense|ofl|ufl)", re.I)
AVISO = re.compile(r"^notice", re.I)


def cargo(*args):
    r = subprocess.run(["cargo", *args], capture_output=True, encoding="utf-8")
    if r.returncode != 0:
        sys.exit("cargo " + args[0] + " falhou:\n" + r.stderr)
    return r.stdout


def opcoes(expressao):
    """A expressão SPDX como lista de escolhas; cada escolha é o conjunto a cumprir."""
    fichas = re.findall(r"\(|\)|[^\s()/]+|/", expressao)
    fichas = ["OR" if f == "/" else f for f in fichas]
    pos = 0

    def fator():
        nonlocal pos
        f = fichas[pos]
        pos += 1
        if f == "(":
            r = ou()
            pos += 1
            return r
        if pos < len(fichas) and fichas[pos] == "WITH":
            pos += 2
        return [[f.removesuffix("+").removesuffix("-or-later")]]

    def e():
        nonlocal pos
        r = fator()
        while pos < len(fichas) and fichas[pos] == "AND":
            pos += 1
            d = fator()
            r = [a + [x for x in b if x not in a] for a in r for b in d]
        return r

    def ou():
        nonlocal pos
        r = e()
        while pos < len(fichas) and fichas[pos] == "OR":
            pos += 1
            r = r + e()
        return r

    try:
        return ou()
    except IndexError:
        return []


def ler(caminho):
    with open(caminho, "rb") as f:
        t = f.read().decode("utf-8", "replace")
    t = t.lstrip("\ufeff").replace("\r\n", "\n").replace("\f", "\n")
    return "\n".join(l.rstrip() for l in t.split("\n")).strip("\n")


def simples(texto):
    return re.sub(r"[\s/*#]+", " ", texto).lower()


def quais(texto):
    s = simples(texto)
    v = {k for k, m in MARCAS.items() if simples(m) in s}
    if "BSD-3-Clause" in v:
        v.discard("BSD-2-Clause")
    return v


def textos_do_pacote(pasta, fundo):
    """Os arquivos de licença do pacote: (nome, texto, licenças que ele traz)."""
    v = []
    for raiz, pastas, arquivos in os.walk(pasta):
        nivel = os.path.relpath(raiz, pasta).count(os.sep) + (raiz != pasta)
        dentro = NOMES.search(os.path.basename(raiz)) is not None and raiz != pasta
        if nivel >= 2:
            pastas.clear()
        for a in sorted(arquivos):
            if raiz != pasta and not fundo and not dentro:
                continue
            if a.endswith((".rs", ".toml", ".py", ".ttf")):
                continue
            if NOMES.search(a) or dentro:
                t = ler(os.path.join(raiz, a))
                v.append((a, t, quais(t)))
        pastas.sort()
    return v


def escolher(expressao, pasta):
    """(licenças seguidas, textos, faltas, desconhecidas) do pacote."""
    ops = opcoes(expressao)
    raiz = textos_do_pacote(pasta, False)
    tem = set().union(*(q for _, _, q in raiz)) if raiz else set()

    def ordem(op):
        cobertas = sum(1 for l in op if l in tem)
        lista = COM_TEXTO if cobertas == len(op) else SEM_TEXTO
        posicao = min((lista.index(l) if l in lista else 90) for l in op)
        # Uma licença que o script não conhece (a GPL, por exemplo) só entra sem outra saída.
        return (any(l not in MARCAS for l in op), -cobertas / len(op), posicao)

    if not ops:
        return [], [], [], [expressao]
    op = min(ops, key=ordem)
    todos = None
    textos, faltas, desconhecidas = [], [], []
    for l in op:
        if l not in MARCAS:
            desconhecidas.append(l)
            continue
        achados = [t for _, t, q in raiz if l in q]
        if not achados:
            todos = textos_do_pacote(pasta, True) if todos is None else todos
            # Num subdiretório, a licença comum pode ser a de um arquivo só: não serve.
            achados = [t for _, t, q in todos if l in q] if l not in COM_TEXTO else []
        if achados:
            textos += [t for t in achados[:1] if t not in textos]
        else:
            faltas.append(l)
    if "Apache-2.0" in op:
        for a in sorted(os.listdir(pasta)):
            if AVISO.match(a) and os.path.isfile(os.path.join(pasta, a)):
                textos.append(ler(os.path.join(pasta, a)))
    return op, textos, faltas, desconhecidas


def autores(p, textos):
    nomes = [re.sub(r"\s*<[^>]*>", "", a).strip() for a in p.get("authors") or []]
    nomes = [n for n in nomes if n]
    if nomes:
        return ", ".join(nomes)
    for t in textos:
        for l in t.split("\n")[:12]:
            l = l.strip(" /*#")
            if re.match(r"copyright\b", l, re.I) and "license" not in l.lower():
                return l
    return ""


def gerar(pacote, alvo):
    avisos = []
    arvore = cargo(
        "tree", "--offline", "-p", pacote, "-e", "normal,no-proc-macro",
        "--target", alvo, "--prefix", "none", "--format", "{p}",
    )
    vao = set()
    for l in arvore.splitlines():
        m = re.match(r"(\S+) v(\S+)", l)
        if m:
            vao.add((m.group(1), m.group(2)))
    dados = json.loads(
        cargo("metadata", "--offline", "--format-version", "1", "--filter-platform", alvo)
    )
    textos, indice, bibliotecas = [], {}, []

    def guardar(t):
        # O mesmo texto com quebras de linha diferentes entra uma vez só.
        k = simples(t)
        if k not in indice:
            indice[k] = len(textos)
            textos.append(t)
        return indice[k]

    for p in sorted(dados["packages"], key=lambda p: (p["name"].lower(), p["version"])):
        nome = p["name"]
        if (nome, p["version"]) not in vao:
            continue
        # As crates do próprio UTSim (a família e o app).
        if p["source"] is None or "utsim-familia" in p["source"]:
            continue
        quem = f"{nome} {p['version']}"
        pasta = os.path.dirname(p["manifest_path"])
        licenca = p.get("license") or ""
        usada, doc, faltas, desconhecidas = [], [], [], []
        if licenca:
            usada, doc, faltas, desconhecidas = escolher(licenca, pasta)
        elif p.get("license_file"):
            doc = [ler(os.path.join(pasta, p["license_file"]))]
            avisos.append(f"{quem}: só aponta um arquivo de licença ({p['license_file']}); confira")
        else:
            avisos.append(f"{quem}: o pacote não declara licença; confira em {pasta}")
        for l in desconhecidas:
            avisos.append(f"{quem}: licença desconhecida ({l}); confira em {pasta}")
        padrao = False
        quem_fez = autores(p, doc)
        for l in faltas:
            arquivo = os.path.join(PADRAO, l + ".txt")
            if os.path.isfile(arquivo):
                doc.append(ler(arquivo))
                padrao = True
            else:
                avisos.append(f"{quem}: sem o texto da {l} no pacote nem o padrão em licencas/")
        b = {
            "nome": nome,
            "versao": p["version"],
            "autores": quem_fez,
            "licenca": licenca,
            "usada": " AND ".join(usada),
            "endereco": p.get("repository") or p.get("homepage")
            or f"https://crates.io/crates/{nome}",
            "textos": [guardar(t) for t in doc],
        }
        if padrao:
            b["texto_padrao"] = True
        bibliotecas.append(b)
    return {"alvo": alvo, "bibliotecas": bibliotecas, "textos": textos}, avisos


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    a = argparse.ArgumentParser()
    a.add_argument("--pacote", required=True, help="o pacote do executável")
    a.add_argument("--saida", required=True, help="o arquivo da lista")
    a.add_argument("--alvo", default="x86_64-pc-windows-msvc")
    a.add_argument("--conferir", action="store_true", help="só diz se a lista está em dia")
    o = a.parse_args()
    lista, avisos = gerar(o.pacote, o.alvo)
    for x in avisos:
        print("AVISO:", x)
    novo = json.dumps(lista, ensure_ascii=False, indent=1) + "\n"
    velho = ""
    if os.path.isfile(o.saida):
        with open(o.saida, encoding="utf-8") as f:
            velho = f.read()
    n = len(lista["bibliotecas"])
    if velho == novo:
        print(f"créditos em dia: {n} bibliotecas")
        return 0
    if o.conferir:
        try:
            antes = {(b["nome"], b["versao"]) for b in json.loads(velho)["bibliotecas"]}
        except (ValueError, KeyError):
            antes = set()
        agora = {(b["nome"], b["versao"]) for b in lista["bibliotecas"]}
        print(f"AVISO: a lista dos créditos está velha ({o.saida})")
        for sinal, v in (("+", agora - antes), ("-", antes - agora)):
            for nome, versao in sorted(v):
                print(f"  {sinal} {nome} {versao}")
        return 3
    with open(o.saida, "w", encoding="utf-8", newline="\n") as f:
        f.write(novo)
    padrao = [b["nome"] for b in lista["bibliotecas"] if b.get("texto_padrao")]
    print(f"{o.saida}: {n} bibliotecas, {len(lista['textos'])} textos")
    if padrao:
        print(f"com o texto padrão, porque o pacote não traz: {', '.join(padrao)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
