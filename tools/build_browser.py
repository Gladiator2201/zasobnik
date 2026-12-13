import base64, pathlib
d = pathlib.Path(__file__).resolve().parent.parent / "dist"
h = (d / "index.html").read_text(encoding="utf-8")
icon = "data:image/png;base64," + base64.b64encode((d / "icon.png").read_bytes()).decode()
h = h.replace('src="icon.png"', 'src="' + icon + '"').replace('href="icon.png"', 'href="' + icon + '"')
for js in ("search.js", "app.js"):
    h = h.replace('<script src="%s"></script>' % js, "<script>\n" + (d / js).read_text(encoding="utf-8") + "\n</script>")
out = pathlib.Path(__file__).resolve().parent.parent / "Zasobnik-w-przegladarce.html"
out.write_text(h, encoding="utf-8")
print(out, len(h))
