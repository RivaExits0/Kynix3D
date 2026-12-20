# Bracket — L Köşebent (Konsol Braketi)

Taban plakası ile dikey plakadan oluşan bir L-bracket; iki üçgen nervür (gusset) köşeyi destekler. Hem tabanda (Z eksenli) hem dik plakada (Y eksenli) ikişer M8-sınıfı geçme deliği vardır.

![preview](preview.png)

## Ölçüler / Parametreler

Tüm birimler **mm**.

| Parametre | Değer | Açıklama |
| --- | ---: | --- |
| Taban | 60 × 40 × 5 | `box(60, 40, 5, at=(0, 0, 2.5))` (z 0…5) |
| Dik plaka | 60 × 5 × 55 | `box(60, 5, 55, at=(0, -17.5, 32.5))`; tabanın üstünden 55 mm yukarı, toplam yükseklik 60 (z 5…60, y −20…−15) |
| Plaka kalınlığı | 5 | Taban ve dik plaka |
| Nervürler | 2 adet, kalınlık 3, merkez x ±12 | YZ düzleminde üçgen: (Y, Z) = (−16, 4), (10, 4), (−16, 35); tabana/dik plakaya 1 mm gömülü başlar (hacimsel birleşim) |
| Taban delikleri | r 4 (Ø8), 2 adet | x ±20, y 10'da; Z eksenli, h 12 kesim silindiri |
| Dik plaka delikleri | r 4 (Ø8), 2 adet | x ±20, z 45'te; Y eksenli, h 12 kesim silindiri |
| Fileto | r 1 (tüm kenarlar, deliklerden önce) | Yalnızca build123d (CAD) backend'inde uygulanır; mesh backend'de atlanır. Yarıçap nervür kalınlığının (3) yarısından küçük tutulur |

## Parça Listesi

| Parça adı | Ne olduğu |
| --- | --- |
| `bracket` | Taban + dik plaka + iki nervürün tek gövdede birleşmiş hâli; üzerinde 4 delik bulunur |

## Çalıştırma

```bash
cd examples/bracket
doichi3d render model.py -o preview.png
doichi3d views model.py -o sheet.png
doichi3d validate model.py
doichi3d export model.py -o bracket.stl
```

## Kurcalanabilecek Parametreler

- **Boyutlar:** Taban `box(60, 40, 5, ...)`, dik plaka `box(60, 5, 55, ...)` — z konumunu taban üstüyle (z = 5) hizalı tutun.
- **Delikler:** Delik yarıçapı (`cylinder(4, 12, ...)`, r 4), taban deliği konumu (x ±20, y 10) ve dik plaka deliği konumu (x ±20, z 45). Bağlantı elemanınıza göre r değerini büyütüp/küçültebilirsiniz.
- **Nervürler:** `_rib(x_center)` içindeki üçgen noktaları `[(-16, 4), (10, 4), (-16, 35)]`, kalınlık (`extrude_polygon(..., 3)`) ve merkezler (`_rib(-12)`, `_rib(12)`).
- **Fileto:** `bracket.fillet(1)` yarıçapı (delikler açılmadan önce; tüm kenarlar).

## 3D Baskı Notları

- **Taban aşağıda** duracak şekilde basın; dik plaka ve nervürler yukarı doğru yükselir, genel olarak destek gerektirmez.
- Nervürler dik plakayı tabana bağlar ve köşe gerilmesini azaltır; baskıda köşe birleşim çevresinde katman yapışması yük altında kritik noktadır.
- Fileto (r 1) yalnızca CAD backend'inde üretilir; mesh backend'de kenarlar keskin çıkar, bu hem önizleme hem baskı için kabul edilebilir.
- Delikler Ø8 mm'dir; baskı toleransı için civata geçmeden önce deliği gözden geçirmek/raybalama gerekebilir.
