# Screw Cap — Vidalı Kapak

İçi boş bir etek (skirt), dış çevresinde tutma çıkıntıları (grip ridges) ve üstte yükseltilmiş küçük bir disk içeren, nominal 36 mm'lik şişe boynuna uyan bir vidalı kapaktır.

![preview](preview.png)

## Ölçüler / Parametreler

Tüm birimler **mm**.

| Parametre | Değer | Açıklama |
| --- | ---: | --- |
| Dış çap / boy | r 22 (Ø44) × 18 | `cylinder(22, 18, at=(0, 0, 9))` (z 0…18) |
| İç oyuk | r 18 (Ø36) × 15 | `cylinder(18, 15, at=(0, 0, 4.5))`; alttan açık, nominal 36 mm boyuna uyar |
| Etek kalınlığı | 4 | Dış yarıçap 22 − iç yarıçap 18 |
| Tavan kalınlığı | 6 | Oyuk üstü z 12 ile dış üst z 18 arası |
| Tutma çıkıntıları | 24 adet, 5 × 3 × 12 kutu | Merkez yarıçapı r = 21.5'te (radyal 19…24: eteğe 3 mm gömülü, 2 mm çıkıntılı, iç cidara r 18 ulaşmaz), Z etrafında her 15°'de bir döndürülür; `cap` gövdesine unionlanır |
| Üst disk | r 10 (Ø20) × 1.5 | Kapak üstünde yükseltilmiş detay (z 18…19.5) |

## Parça Listesi

| Parça adı | Ne olduğu |
| --- | --- |
| `cap` | Dış silindirden iç oyuk çıkarılıp 24 tutma çıkıntısının unionlanmasıyla oluşan tek parça kapak gövdesi |
| `top_disc` | Üstteki r 10'luk yükseltilmiş disk (bilgilendirici/görsel detay) |

## Çalıştırma

```bash
cd examples/screw_cap
doichi3d render model.py -o preview.png
doichi3d views model.py -o sheet.png
doichi3d validate model.py
doichi3d export model.py -o screw_cap.stl
```

## Kurcalanabilecek Parametreler

- **Boyuna uyum:** İç yarıçap `cylinder(18, 15, ...)` — şişe boynunuzun gerçek çapına göre değiştirin; etek kalınlığı dış yarıçapla (22) birlikte ayarlanır.
- **Boy / tavan:** Dış `cylinder(22, 18, at=(0, 0, 9))` yüksekliği ve iç oyuğun konumu/yüksekliği (`at=(0, 0, 4.5)`, h 15) tavan kalınlığını (6 mm) belirler.
- **Tutma çıkıntıları:** Sayı `range(24)`, aralık `i * 15` derece (360 ÷ 24), çıkıntı boyutu `box(5, 3, 12, at=(21.5, 0, 9))` ve yerleştirme yarıçapı (21.5).
- **Üst disk:** `cylinder(10, 1.5, at=(0, 0, 18.75))` yarıçap ve kalınlık.

## 3D Baskı Notları

- Kapak, ters (üstü tablada, etek yukarıda) basılırsa iç oyuk destek gerektirmeden oluşur; düz basılırsa (açıklık aşağıda) tavan iç kısmı köprüleme gerektirir.
- İç oyuk Ø36 mm nominaldir; gerçek şişe boynuna rahat oturması için bir deneme baskısıyla uyumu kontrol edin ve gerekirse iç yarıçapı büyütün.
- Tutma çıkıntıları kapak gövdesiyle çakışacak (iç içe) şekilde yerleştirilmiştir; baskıda tek gövde olarak birleşirler, ayrıca yapıştırma gerekmez.
- Çıkıntıların 15° aralıkla dizilmesi, küçük parmağın kavrama için yeterli yüzey sağlar; daha kaba kavrama isterseniz çıkıntı sayısını azaltıp boyutunu büyütün.
