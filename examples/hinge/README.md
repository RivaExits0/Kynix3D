# Hinge — Monte Edilmiş Menteşe

İki yaprak plaka (sol/sağ), birbirine geçen mafsal gövdeleri (knuckle), bir pim ve iki pim başlığı içeren monte edilmiş bir alın (butt) menteşedir. Pim ekseni Y boyunca, (0, 0, 12) merkezlidir; mafsallar pim için boşluk bırakılarak delinmiştir.

![preview](preview.png)

## Ölçüler / Parametreler

Tüm birimler **mm**.

| Parametre | Değer | Açıklama |
| --- | ---: | --- |
| Yaprak plakası | 29 × 36 × 3 (her biri) | z 9…12; merkez x ∓17.5, yani x \|3…32\| |
| Mafsal gövdesi yarıçapı | r 6 (Ø12) | Pim ekseninde (0, ·, 12), Y eksenli |
| Mafsal segmentleri | Sol: 2 × 13.6; Sağ: 1 × 7.6 | Sol merkezler y −11.2, +11.2; sağ merkez y 0; komşu segmentler arası 0.6 mm eksenel boşluk |
| Pim yuvası (boşluk) | r 2.8 | Mafsal boyunca delinmiş kanal, h 44 |
| Pim | r 2.5 (Ø5) × 44 | Y eksenli; yuva ile arasında 0.3 mm radyal boşluk |
| Vida delikleri | r 2.5 (Ø5), yaprak başına 2 adet | x ±22, y ±10'da, Z eksenli |
| Pim başlıkları | r 4 (Ø8) × 3, 2 adet | Merkez y ±23.5 (pim uçlarının karşısında) |

## Parça Listesi

| Parça adı | Ne olduğu |
| --- | --- |
| `left_leaf` | Sol plaka + iki mafsal segmenti (13.6'lık), pim yuvası ve 2 vida deliği ile |
| `right_leaf` | Sağ plaka + tek mafsal segmenti (7.6'lık), pim yuvası ve 2 vida deliği ile |
| `pin` | İki yaprağın mafsallarından geçen pim (r 2.5 × 44) |
| `front_cap` | Pimin ön ucundaki başlık (y = −23.5) |
| `back_cap` | Pimin arka ucundaki başlık (y = +23.5) |

## Çalıştırma

```bash
cd examples/hinge
doichi3d render model.py -o preview.png
doichi3d views model.py -o sheet.png
doichi3d validate model.py
doichi3d export model.py -o hinge.stl
```

## Kurcalanabilecek Parametreler

- **Yaprak boyutu:** `box(29, 36, 3, at=(side * 17.5, 0, 10.5))` — plaka genişliği (29), uzunluğu (36) ve kalınlığı (3); x merkezi, mafsal çeperiyle plaka kenarı arasında kalacak şekilde.
- **Mafsal segmentleri:** `_leaf()` içindeki `[(-11.2, 13.6), (11.2, 13.6)]` / `[(0, 7.6)]` (y merkezi, boy) listeleri. Sol ve sağ segmentler Y boyunca 0.6 mm boşlukla ardışık dizilmelidir; toplam boy, plaka uzunluğunu (36) geçmemelidir.
- **Boşluk:** Pim yuvası `cylinder(2.8, 44, ...)` ile pim `cylinder(2.5, 44, ...)` yarıçap farkı (0.3 mm). Baskı toleransında sıkışma olursa bu farkı büyütün.
- **Delikler ve başlık:** Vida delikleri `cylinder(2.5, 10, at=(side * 22, y, 10.5))` konumu/yarıçapı; başlıklar `cylinder(4, 3, axis="Y", ...)`.

## 3D Baskı Notları

- Parçalar (iki yaprak, pim, iki başlık) ayrı ayrı basılıp sonra monte edilir.
- Pim–yuva radyal boşluğu 0.3 mm'dir (r 2.8 yuva / r 2.5 pim); FDM baskıda hâlâ sıkışma olursa yuvayı r 3.0'a büyütmek dönmeyi kolaylaştırır.
- Yaprakları tabla düz (z 9…12 plaka yatay) basmak mafsal gövdelerinin alt yarısında destek gerektirebilir; gövdeyi ekseni boyunca yatırarak basmak destek ihtiyacını değiştirebilir — deneme baskısıyla doğrulayın.
- Pim başlıkları pim uçlarına takılan ayrı parçalardır; pimden gevşek düşmemeleri için gerekirse yapıştırılabilirler.
