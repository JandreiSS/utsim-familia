## abertura.rs: a abertura comum dos apps
abertura-o_que_fazer = What do you want to do?
abertura-onde_salvo = Where it is saved
abertura-nada_aberto = Nothing opened yet.
abertura-nada_aberto_texto = What you open or create shows up here, to come back with one click.
abertura-aberto_agora = Open now:
abertura-mostrar_no_explorador = Show in Explorer
abertura-abrir = Open
abertura-nao_encontrada = not found
abertura-tirar_da_lista = Remove from list

## arquivos.rs: os filtros do seletor e o campo de caminho
arquivos-filtro_ron = UTSim model (.ron)
arquivos-filtro_csv = CSV table (.csv, .txt)
arquivos-filtro_planilha = Spreadsheet (.csv, .txt, .xlsx)
arquivos-filtro_pdf = PDF (.pdf)
arquivos-filtro_html = Web page (.html)
arquivos-procurar = Browse…
arquivos-ajuda = Opens the file explorer to choose.
arquivos-dica_pasta = folder: type it or click Browse…
arquivos-dica_arquivo = file: type it or click Browse…
arquivos-todos_os_arquivos = All files

## campos.rs: o campo de data. `{limite}` é trocado pelo app, não pelo Fluent
campos-data_dica = YYYY-MM-DD
campos-data_invalida = Invalid date. Write it as YYYY-MM-DD or pick it in the calendar.
campos-data_antes = This date comes before {"{"}limite{"}"}.
campos-hora_dica = HH:MM
campos-hora_invalida = Invalid time. Use HH:MM, from 00:00 to 23:59.
campos-data_hora_dica = YYYY-MM-DD HH:MM
campos-data_hora_invalida = Invalid date and time. Use YYYY-MM-DD HH:MM (or DD/MM/YYYY HH:MM).
campos-confirmar = Confirm
campos-confirmar_dica = Click to confirm. This cannot be undone.
campos-cancelar = Cancel

## documento.rs: começar sem salvar, "Não salvo" e a pergunta ao fechar
documento-pergunta_titulo = Save the changes?
documento-pergunta_texto = There are changes that have not been saved yet. If you do not save, they are lost.
documento-salvar = Save
documento-salvar_como = Save as…
documento-nao_salvar = Don't save
documento-cancelar = Cancel
documento-nao_salvo = Not saved
documento-nao_salvo_ajuda = This work is not stored anywhere yet. Use Save (Ctrl+S).
documento-salvo = Saved
documento-sem_nome = Untitled
documento-salve_primeiro = Save first to use this.
documento-automatico = AutoSave
documento-automatico_ajuda = On, it saves by itself after every change. Off, it saves only on Save (Ctrl+S).

# A janela Créditos (creditos.rs)
creditos-titulo = Credits
creditos-dica = The fonts, the libraries and everything this app uses from other people, with their licenses
creditos-intro = { $app } uses the work of these people and projects. The text can be selected and copied.
creditos-buscar = Search:
creditos-copiar = Copy all
creditos-copiar_dica = Copies all the credits, with the license texts
creditos-do_app = In this app
creditos-fontes = Fonts
creditos-bibliotecas = { $n ->
    [0] Rust libraries
    [one] 1 Rust library
   *[other] { $n } Rust libraries
}
creditos-autor = Authors
creditos-licenca = License
creditos-endereco = Address
creditos-uso = Where it is used
creditos-frase = Attribution
creditos-abrir = Open the address
creditos-texto = License text
creditos-texto_padrao = The package does not include the license text; this is its standard text.
creditos-sem_licenca = not declared
creditos-usada_sob = { $l } (followed here: { $u })
creditos-nada_achado = Nothing with that name.
creditos-fonte_texto = The text on the screen, when the system font is not available.
creditos-fonte_mono = Fixed-width numbers and text.
creditos-fonte_simbolos = The symbols and emoji.

## calendario.rs: { $m } é o nome do mês e { $a } o ano
calendario-escolher = Pick in the calendar
calendario-hoje = Today
calendario-limpar = Clear
calendario-ano_anterior = Previous year
calendario-ano_seguinte = Next year
calendario-mes_anterior = Previous month
calendario-mes_seguinte = Next month
calendario-titulo = { $m } { $a }
calendario-mes_1 = January
calendario-mes_2 = February
calendario-mes_3 = March
calendario-mes_4 = April
calendario-mes_5 = May
calendario-mes_6 = June
calendario-mes_7 = July
calendario-mes_8 = August
calendario-mes_9 = September
calendario-mes_10 = October
calendario-mes_11 = November
calendario-mes_12 = December
calendario-dom = Sun
calendario-seg = Mon
calendario-ter = Tue
calendario-qua = Wed
calendario-qui = Thu
calendario-sex = Fri
calendario-sab = Sat
