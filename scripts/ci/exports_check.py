"""Create an offer with the packaged MCP server and export it in four languages. Usage: exports_check.py METRIKA_MCP OUTPUT_DIR"""
import json, os, re, subprocess, sys, zipfile

mcp, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
ITALIAN = re.compile(r"\b(Progetto|Ricapitolazione|Capitolo|Descrizione|Quantità|Prezzo|Importo|Totale|Ribasso|Sconto|Trattenuta|Deduzione)\b")
bad = 0
for lang in ("it", "de", "fr", "en"):
    db = os.path.join(out, f"{lang}.db")
    p = subprocess.Popen([mcp], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8", env=dict(os.environ, METRIKA_DB_PATH=db))
    n = 0

    def rpc(method, params):
        global n
        n += 1
        p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
        p.stdin.flush()
        return json.loads(p.stdout.readline())

    def tool(name, /, **args):
        r = rpc("tools/call", {"name": name, "arguments": args})
        if "error" in r or r["result"].get("isError"):
            sys.exit(f"{name}: {json.dumps(r)[:400]}")
        return json.loads(r["result"]["content"][0]["text"])

    rpc("initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "ci", "version": "1"}})
    pr = tool("project_create", number="1", name="Demo")
    d = tool("document_create", project_id=pr["id"], number="7", title="Test", language=lang)["id"]
    tool("document_add_position", document_id=d, chapter_code="901", pos_number="111", description="Demo ä ö ü é", line_type="free", quantity=10, unit_price=5, unit="m3")
    tool("document_set_conditions", document_id=d, discount_pct=3, vat_pct=8.1)
    base = os.path.join(out, f"Büro {lang}")
    tool("export_pdf_advanced", document_id=d, output_path=base + ".pdf", include_qr_bill=True)
    tool("export_docx", document_id=d, output_path=base + ".docx")
    tool("export_xlsx", document_id=d, output_path=base + ".xlsx")
    p.kill()
    text = zipfile.ZipFile(base + ".docx").read("word/document.xml").decode() + zipfile.ZipFile(base + ".xlsx").read("xl/worksheets/sheet1.xml").decode()
    left = sorted(set(ITALIAN.findall(text)))
    size = os.path.getsize(base + ".pdf")
    print(lang, "pdf", size, "italian words:", left if lang != "it" else "-")
    bad += size < 5000 or (lang != "it" and bool(left))
sys.exit(bad)
