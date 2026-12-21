---
description: "Kynix3D modelinde validate --strict çalıştırır, sorunları düzeltir ve istenen formatta/modda export eder"
argument-hint: "[model.py yolu] [format: stl|step|glb|obj|3mf] [mod: fused|per-part]"
allowed-tools:
  - Bash(kynix3d *)
  - Bash(ls *)
  - Bash(stat *)
  - Read
  - Edit
  - Glob
  - Grep
---

Kullanıcı isteği: $ARGUMENTS

Buradan model yolu (örn. `model.py`), format (`stl|step|glb|obj|3mf`) ve mod (`fused` / `per-part` / varsayılan assembly) çıkar; örn. `model.py step fused` veya `examples/bracket/model.py glb per-part`. Yol yoksa `model.py`, format yoksa `stl`, mod yoksa assembly varsay ve varsayımı nihai raporda belirt.

## 1) Envanter

```sh
kynix3d model info <model.py> --json
```

Parça adlarını ve boyutları al. Ortam/backend şüphesi varsa (özellikle STEP isteniyorsa) `kynix3d model doctor` koş — STEP, build123d (cad) backend'i ister, mesh backend'de hata verir.

## 2) Validate --strict

```sh
kynix3d model validate <model.py> --strict --json
```

- `--strict`: uyarıları da başarısız sayar (çıkış kodu 1). `--json`: makinece okunabilir rapor; `issues[]` içindeki her öğe `{level, part, message}` taşır.
- İnsan okur özeti için `--json` olmadan da koşabilirsin: `OK/FAIL`, size, volume, parça sayısı ve `[parça]` etiketli sorun satırları.
- Çıkış kodu 2 (`error: ...`) validate başarısızlığı değildir; model yüklenemiyordur (tekrarlanan parça adı, sözdizimi hatası vb.). `--verbose` ile ayrıntıyı al, `model.py`'yi düzelt, tekrar dene.

## 3) Düzeltme döngüsü

`OK` (çıkış 0) alana kadar export etme:

1. Her sorunu ilgili parçada gider: `issue.part` alanı hangi `m.add("<parça>", ...)` satırına karşılık geldiğini gösterir.
   - Örtüşme/intersect sorunları → parça konumunu (`at=`) veya boyutunu ayarla; yanlışlıkla iç içe geçen katıları ayır ya da bilinçliyse parçaları birleştir.
   - Watertight/kapalı katı sorunları → boolean kesim yönünü ve boşluk hesabını gözden geçir; kesimi yapan katının dışarı taşması gereken yerlerde taşmadığını doğrula.
   - Boyut/basılabilirlik uyarıları → `info --json` çıktısındaki gerçek ölçüleri isteğin ölçüleriyle karşılaştır.
2. Geometrik düzeltme yaptıysan görseli de doğrula: `kynix3d model render <model.py> -o preview.png` + `Read` ile PNG'yi incele.
3. `kynix3d model validate <model.py> --strict --json` tekrar koş. Tüm sorunlar gidene kadar döngüyü sürdür.

## 4) Export

Format haritası: `stl`, `step`, `glb`, `obj`. Format `-o` uzantısından çıkarılır (`.stp` de `step` sayılır); uzantı `--format` ile çelişirse hata verir — uzantıyı ya da `--format`ı eşleştir.

```sh
# Varsayılan: assembly (parçalar ayrı kalır; GLB adları korur, STL tek dosyada birleştirir)
kynix3d model export <model.py> -o model.stl
# Tek katı: tüm parçaları unionlar
kynix3d model export <model.py> -o model.step --fused
# Parça başına dosya: -o bir klasördür, formatı açıkça ver (yoksa stl olur)
kynix3d model export <model.py> -o parts_out --per-part --format glb
```

- `--fused` ve `--per-part` birlikte kullanılamaz (karşılıklı dışlayan bayraklar).
- `--per-part` ile her parça için `<klasör>/<parça_adı>.<format>` dosyası yazılır.
- STEP export build123d backend'i gerektirir. Backend yoksa hatayı kullanıcıya bildir; onun onayı olmadan sessizce `stl`'e düşürme ya da format değiştirme. Kuruluysa `--backend build123d` ortak bayrağıyla dene.
- `--tolerance` (varsayılan 0.1 mm) mesh ayrıntılandırmasını etkiler; değiştirirsen raporda belirt.
- `kynix3d model build <model.py> -o out.stl` de export yapar ama `--fused`/`--per-part` desteklemez; mod gerekiyorsa `export` kullan.

## 5) Çıktıyı doğrula

CLI her yazılan yol için `exported: <yol> (<boyut> bytes)` basar. Dosyaların varlığını ve sıfırdan büyük boyutunu kontrol et (`ls -l` / `stat`). Boş ya da eksik dosya varsa başarısız say, nedeni bul ve yeniden export et.

## 6) Rapor

- Validate --strict: baştaki sorun listesi ve her birinin nasıl düzeltildiği; son durum `OK`.
- Çalıştırdığın export komutu (aynen) ve üretilen dosyalar + boyutları.
- Kullandığın varsayımlar (format/mod belirtilmemişse ne seçtin) ve kalan riskler (örn. STEP için backend yokluğu).
