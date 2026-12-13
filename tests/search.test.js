const assert = require("assert");
const S = require("../dist/search.js");
const list = [
  { id: "a", title: "Styl Jana Bułhaka — sepia", text: "Pictorialist photograph, warm sepia tones" },
  { id: "b", title: "Łąka o świcie", text: "Meadow at dawn, mgła" },
  { id: "c", title: "Zamek w Lwówku", text: "castle, ŻÓŁTE światło" },
];
let n = 0; const t = (name, fn) => { fn(); n++; console.log("ok -", name); };
t("pusty = wszystko", () => assert.strictEqual(S.filter(list, "  ").length, 3));
t("bez polskich znakow", () => assert.deepStrictEqual(S.filter(list, "bulhak").map(x => x.id), ["a"]));
t("z polskimi znakami", () => assert.deepStrictEqual(S.filter(list, "BUŁHAK").map(x => x.id), ["a"]));
t("ł i ą", () => assert.deepStrictEqual(S.filter(list, "laka").map(x => x.id), ["b"]));
t("szuka w tresci", () => assert.deepStrictEqual(S.filter(list, "mgla").map(x => x.id), ["b"]));
t("kilka slow = wszystkie musza pasowac", () => { assert.deepStrictEqual(S.filter(list, "zolte zamek").map(x => x.id), ["c"]); assert.strictEqual(S.filter(list, "zamek sepia").length, 0); });
t("podswietlenie zachowuje oryginal", () => assert.strictEqual(S.highlight("ŻÓŁTE światło", S.terms("zolte swiat")), "<mark>ŻÓŁTE</mark> <mark>świat</mark>ło"));
t("podswietlenie escapuje html", () => assert.strictEqual(S.highlight("<b>ala</b>", S.terms("ala")), "&lt;b&gt;<mark>ala</mark>&lt;/b&gt;"));
t("nakladajace sie trafienia", () => assert.strictEqual(S.highlight("sepia", S.terms("sep epi")), "<mark>sepi</mark>a"));
t("emoji nie psuje indeksow", () => assert.strictEqual(S.highlight("😀 Łódź", S.terms("lodz")), "😀 <mark>Łódź</mark>"));
t("import tablicy Marysi", () => { const r = S.parseImport(JSON.stringify(list)); assert.strictEqual(r.length, 3); assert.strictEqual(r[1].title, "Łąka o świcie"); });
t("import kopii zasobnika", () => assert.strictEqual(S.parseImport({ app: "zasobnik", prompts: list }).length, 3));
t("import zlego pliku", () => assert.throws(() => S.parseImport({ x: 1 })));
t("scalanie bez duplikatow", () => {
  const r = S.mergePrompts(list, [{ id: "a", title: "x", text: "Pictorialist  photograph, WARM sepia tones" }, { id: "a", title: "nowy", text: "inny" }]);
  assert.strictEqual(r.added, 1); assert.strictEqual(r.skipped, 1); assert.strictEqual(r.list.length, 4); assert.notStrictEqual(r.list[3].id, "a");
});
console.log("WSZYSTKIE TESTY OK:", n);
