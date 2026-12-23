# Kepçe - Önüne Hazır Konanı Yeme Sanatı

Türkiye genelindeki KYK yurt yemek menülerini toplayıp web arayüzü ve REST API üzerinden sunan bir proje.

## Yasal Sorumluluk Reddi

Kepçe'nin Gençlik ve Spor Bakanlığı veya Kredi ve Yurtlar Kurumu ile hiçbir kurumsal bağı yoktur. Menü, gramaj ve fiyat bilgileri kamuya açık yurt duyurularından ve öğrenci katkılarından derlenir.

## Öne Çıkan Özellikler

- Anahtarsız okuma yapılabilen REST API
- Reklamsız ve takip çerezsiz web arayüzü
- Türkiye genelindeki KYK yurtlarının günlük menüleri, kalori ve fiyat bilgileri ile geçmiş arşivi
- Sunulan illerde çölyak menü görünümü

## REST API Hızlı Başlangıç

```bash
# İstanbul için bugünün menüsünü getir
curl -s -H "User-Agent: Uygulamam/1.0 (+https://ornek.com)" \
  "https://kepce.org/api/v1/menus?city=istanbul&date=today"
```

<details>
<summary>Örnek JSON Yanıtı</summary>

```json
[
  {
    "id": 1042,
    "city_name": "İstanbul",
    "city_slug": "istanbul",
    "serve_date": "2026-05-01",
    "meal_type": "dinner",
    "source_type": "kepce",
    "status": "approved",
    "items": [
      {
        "order_index": 0,
        "name": "Mercimek Çorbası",
        "is_alternative": false,
        "amount": "200 ml",
        "calories": 140,
        "price": 18.0,
        "category": "ÇORBA ÇEŞİTLERİ",
        "master_data": {
          "dish_id": 10,
          "name": "Mercimek Çorbası",
          "is_celiac": false,
          "is_vegan": true,
          "is_vegetarian": true,
          "estimated_calories": 140
        }
      },
      {
        "order_index": 1,
        "name": "Tavuk Sote",
        "is_alternative": false,
        "amount": "180 g",
        "calories": 260,
        "price": 45.0,
        "category": "KEMİKSİZ TAVUK YEMEKLERİ",
        "master_data": {
          "dish_id": 16919,
          "name": "Tavuk Sote",
          "is_celiac": false,
          "is_vegan": false,
          "is_vegetarian": false,
          "estimated_calories": 260
        }
      },
      {
        "order_index": 2,
        "name": "Pirinç Pilavı",
        "is_alternative": false,
        "amount": "150 g",
        "calories": 220,
        "price": 20.0,
        "category": "PİRİNÇ PİLAVI ÇEŞİTLERİ",
        "master_data": {
          "dish_id": 311,
          "name": "Pirinç Pilavı",
          "is_celiac": false,
          "is_vegan": true,
          "is_vegetarian": true,
          "estimated_calories": 220
        }
      }
    ],
    "comment_count": 12,
    "rating_sum": 48,
    "vote_count": 10,
    "calculated_calories": 620
  }
]
```
</details>

Oran sınırları, atıf kuralları ve tüm uç noktalar için [kepce.org/api](https://kepce.org/api) sayfasına veya [REST API Referansı](docs/api/README.md) belgesine bakabilirsin.

## Ekran Görüntüleri

<div align="center">
<table width="100%">
<tr>
<td align="center" width="76.5%">
<img src="docs/images/masaüstü-koyu.png" alt="Kepçe Masaüstü (Koyu Tema)" width="100%"/>
</td>
<td align="center" width="23.5%">
<img src="docs/images/mobil-açık.png" alt="Kepçe Mobil (Açık Tema)" width="100%"/>
</td>
</tr>
</table>
</div>

## Dokümantasyon

- [Sistem Mimarisi ve Veri Akışı](docs/architecture/ARCHITECTURE.md)
- [REST API Referansı](docs/api/README.md)
- [Katkıda Bulunma Rehberi](CONTRIBUTING.md)
- [Güvenlik Politikası](SECURITY.md)
- [Topluluk Kuralları](CODE_OF_CONDUCT.md)

## Kurulum ve Çalıştırma

Gereksinimler: Rust `1.85+`, Node.js `22.17+` veya `26 LTS` ve Docker veya Podman.  
*Windows ortamında betikleri çalıştırmak için WSL önerilir.*

### 1. Yerel Geliştirme

Sistemi tek komutla yerel olarak başlatmak için `manage.sh` yönetim betiğini kullanabilirsiniz:

```bash
# Örnek ortam değişkenlerini hazırla
cp .env.example .env

# Tüm servisleri yerel makinede ayağa kaldır
./manage.sh start

# Servislerin durumunu gör
./manage.sh status

# Logları canlı takip et
./manage.sh logs api
./manage.sh logs web
./manage.sh logs db

# Durdur
./manage.sh stop
```

### 2. Konteynerli Dağıtım
```bash
# Konteynerleri kaynaktan derle ve arka planda çalıştır
docker compose -p kepce --env-file .env \
  -f ops/compose/docker-compose.yml \
  -f ops/compose/docker-compose.build.yml \
  -f ops/compose/docker-compose.prod.yml up -d --build

# Konteyner loglarını takip et
docker compose -p kepce --env-file .env \
  -f ops/compose/docker-compose.yml \
  -f ops/compose/docker-compose.build.yml \
  -f ops/compose/docker-compose.prod.yml logs -f
```

## Katkıda Bulunma

Yeni özellikler eklemek, hata bildirmek veya dokümantasyonu geliştirmek isterseniz bir [Issue](https://github.com/koder-cog/kepce/issues) açabilir veya Pull Request gönderebilirsiniz.

## Lisans ve Marka

Telif Hakkı (C) 2026 Kepçe Katkıda Bulunanları.

- Kaynak kodlar **GNU Affero General Public License v3.0** altındadır. Şartlar için [LICENSE](LICENSE) dosyasına veya [gayriresmî Türkçe çevirisine](LICENSE_TR) bakabilirsiniz.
- "Kepçe" adı, logosu ve alan adı kullanım şartları [TRADEMARK.md](TRADEMARK.md) ve Türkçe [TRADEMARK_TR.md](TRADEMARK_TR.md) dosyalarında yer alır.
