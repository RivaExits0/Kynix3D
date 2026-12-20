# Box with Lid — Kapaklı Kutu

İçi boş bir saklama kutusu; üstüne oturan bir kapak tablası, kapağın üstünde bir tutamaç topuzu ve kutunun altında dört ayak bulunur. Gövde, üstten açık bir oyuk (kavite) ile 3 mm duvar/tabana sahiptir.

![preview](preview.png)

## Ölçüler / Parametreler

Tüm birimler **mm**.

| Parametre | Değer | Açıklama |
| --- | ---: | --- |
| Gövde dış boyut | 60 × 40 × 25 | `box(60, 40, 25)` |
| İç oyuk (kavite) | 54 × 34 × 22 | `box(54, 34, 22, at=(0, 0, 1.5))`, üstten açık |
| Duvar / taban kalınlığı | 3 | Dış boyut − oyuk farkından |
| Kapak | 62 × 42 × 4 | Gövdenin her yanından 1 mm taşar, gövde üstüne oturur (z 12.5…16.5) |
| Topuz (knob) | r 6 × h 6 (Ø12 × 6) | Kapağın üstünde (z 16.5…22.5) |
| Ayaklar | r 3 × h 3 (Ø6 × 3), 4 adet | Konumlar x ±24, y ±14 (z −15.5…−12.5) |

## Parça Listesi

| Parça adı | Ne olduğu |
| --- | --- |
| `body` | Dış kutudan oyuk çıkarılarak elde edilen içi boş gövde |
| `lid` | Gövde üstüne oturan 62 × 42 × 4 kapak tablası |
| `knob` | Kapağın ortasındaki silindirik tutamaç |
| `feet` | Altındaki dört silindirik ayak; kodda `union` ile tek parça altında toplanır |

## Çalıştırma

```bash
cd examples/box_with_lid
doichi3d render model.py -o preview.png
doichi3d views model.py -o sheet.png
doichi3d validate model.py
doichi3d export model.py -o box_with_lid.stl
```

## Kurcalanabilecek Parametreler

- **Gövde boyutu / duvar kalınlığı:** `box(60, 40, 25)` dış boyutunu ve oyuk için `box(54, 34, 22, at=(0, 0, 1.5))` değerlerini birlikte değiştirin; duvar kalınlığını korumak için oyuk, dış boyuttan her eksende 2 × duvar kalınlığı küçük olmalıdır.
- **Kapak:** `box(62, 42, 4, at=(0, 0, 14.5))` — taşma payı (1 mm/yan) ve kalınlık (4 mm) buradan ayarlanır; z merkezi, kapak gövde üstüne (z = 12.5) oturacak şekilde kalınlığın yarısı kadar üstte kalmalıdır.
- **Topuz:** `cylinder(6, 6, at=(0, 0, 19.5))` yarıçapı/yüksekliği ve z konumu (kapak üst yüzeyine göre).
- **Ayaklar:** `for x in (-24, 24)` / `for y in (-14, 14)` konumları ile `cylinder(3, 3, ...)` ayak boyutu.

## 3D Baskı Notları

- Parçalar ayrı ayrı basılmaya uygundur; gövdeyi **açık tarafı yukarı** basmak destek gerektirmez.
- Kapak gövdeye geçme/kilitlenme yapmaz, üst yüze sadece *oturur*; yerinde tutmak için ayrıca bir bağlama düşünülmüyorsa kapak ayrı basılıp üstüne konulur.
- 3 mm duvar, tipik FDM/FFF baskıda birkaç perimetreye denk gelir ve rijit bir kutu için yeterlidir.
- `feet` tek parça olarak tanımlansa da dört ayrı silindirden oluşur; dilimleyici yazılımınızda çok-gövdeli parça olarak ele alınabilir veya ayrı ayrı yerleştirilebilir.
