# API Uç Noktaları

Kepçe REST API uç noktaları `https://kepce.org/api/v1` taban adresi üzerinden sunulur.

## 1. Menü Uç Noktaları

Genel menü sorgulama, filtreleme ve arşiv uç noktaları herkese açıktır. İsteğe bağlı olarak kullanıcı oturum jetonuyla da çağrılabilir.

### Menü Listeleme ve Filtreleme
Şehir, tarih, diyet türü veya arşiv yılına göre menü listesi çeker.

```http
GET /api/v1/menus
```

#### Sorgu Parametreleri
- `city` (metin, isteğe bağlı): Şehir kısa adı (`istanbul`, `ankara` gibi).
- `date` (metin, isteğe bağlı): `today` veya `YYYY-MM-DD` biçiminde gün (`2026-09-13`).
- `dietary_type` (metin, isteğe bağlı): Diyet türü filtresi (`normal`, `celiac`).
- `year` (tam sayı, isteğe bağlı): Arşiv yılı (`2026`).
- `month` (tam sayı, isteğe bağlı): Arşiv ayı (`1` ile `12` arası).

#### Örnek İstek
```bash
curl -X GET "https://kepce.org/api/v1/menus?city=istanbul&date=today" \
  -H "Accept: application/json"
```

### Şehir İçin Bugünün Menüsü
Belirtilen şehir (slug veya plaka kodu) için bugünkü menü kayıtlarını (kahvaltı ve akşam) doğrudan döner.

```http
GET /api/v1/menus/today/:city
```

#### Örnek İstek
```bash
curl -X GET "https://kepce.org/api/v1/menus/today/istanbul" \
  -H "Accept: application/json"
```

#### Örnek Yanıt (`200 OK`)
```json
[
  {
    "id": 1420,
    "city_name": "İstanbul",
    "city_slug": "istanbul",
    "serve_date": "2026-09-13",
    "meal_type": "breakfast",
    "source_type": "table",
    "status": "approved",
    "calorie_range_min": 750,
    "calorie_range_max": 900,
    "calculated_calories": 820,
    "vote_count": 48,
    "rating_sum": 32,
    "comment_count": 5,
    "items": [
      {
        "order_index": 0,
        "name": "Patates Kızartması",
        "is_alternative": false,
        "amount": "150 g",
        "calories": 312,
        "price": 35.0,
        "category": "Kahvaltılık Sıcak",
        "master_data": {
          "dish_id": 8101,
          "name": "Patates Kızartması",
          "is_celiac": false,
          "is_vegan": true,
          "is_vegetarian": true,
          "estimated_calories": 310,
          "total_votes": 120,
          "positive_votes": 105,
          "negative_votes": 15,
          "like_ratio": 0.875,
          "dislike_ratio": 0.125
        }
      },
      {
        "order_index": 1,
        "name": "Haşlanmış Yumurta",
        "is_alternative": false,
        "amount": "1 adet L boy",
        "calories": 78,
        "price": 10.0,
        "category": "Kahvaltılık Protein"
      }
    ],
    "takeaways": [
      {
        "name": "1. Soğuk Sandviç Paketi",
        "items": [
          {
            "order_index": 0,
            "name": "Kaşarlı Soğuk Sandviç",
            "is_alternative": false,
            "amount": "1 Adet",
            "calories": 320,
            "price": 40.0,
            "category": "Sandviç"
          }
        ]
      }
    ]
  }
]
```

### Tekil Menü Detayı
Tek bir menü kaydının detaylarını döner.

```http
GET /api/v1/menus/:menu_id
```

### Arşiv Yılları
Bir şehirde onaylı menü kaydı bulunan yılları listeler.

```http
GET /api/v1/menus/archive/years?city=:city_slug
```

### Tarih Aralığına Göre Menü Listesi
Belirtilen şehir için belirli bir tarih aralığındaki onaylı menü kayıtlarını çeker. Geliştirici projeleri ve toplu veri tüketimi için tasarlanmıştır.

```http
GET /api/v1/menus/range
```

#### Sorgu Parametreleri
- `city` (metin, **zorunlu**): Şehir kısa adı (`istanbul`, `ankara` gibi).
- `start_date` (metin, **zorunlu**): Başlangıç tarihi (`YYYY-MM-DD`, örn. `2026-09-01`).
- `end_date` (metin, **zorunlu**): Bitiş tarihi (`YYYY-MM-DD`, örn. `2026-09-30`).
- `dietary_type` (metin, isteğe bağlı): Diyet türü filtresi (`normal`, `celiac`).

#### Doğrulama Kuralları
- `city` parametresi zorunludur.
- `start_date` ve `end_date` geçerli `YYYY-MM-DD` biçiminde olmalıdır.
- `start_date`, `end_date` tarihinden sonra olamaz.
- İki tarih arasındaki fark en fazla **31 gün** (tam bir takvim ayı) olabilir. Kural ihlallerinde `400 Bad Request` yanıtı döner.

#### Örnek İstek
```bash
curl -X GET "https://kepce.org/api/v1/menus/range?city=istanbul&start_date=2026-09-01&end_date=2026-09-30" \
  -H "Accept: application/json"
```


## 2. Kullanıcı Etkileşim Uç Noktaları

### Menüye Oy Verme
Menüye olumlu veya olumsuz oy vermeyi sağlar. İstek başlığında kullanıcı oturum jetonu bulunmalıdır.

```http
POST /api/v1/menus/:menu_id/vote
Authorization: Bearer <JWT_TOKEN>
Content-Type: application/json

{
  "sentiment": "positive"
}
```

- `sentiment`: `"positive"` (beğendim) veya `"negative"` (beğenmedim).
- Hız Sınırı: Kullanıcı veya IP başına dakikada en fazla 10 oy.

### Menü Yorumlarını Okuma
Menüye ait onaylanmış kullanıcı yorumlarını sayfalanmış olarak döner. Herkese açıktır.

```http
GET /api/v1/comments?menu_id=:menu_id&page=1&limit=20
```

### Yorum Ekleme
Menüye yorum gönderir. İstek başlığında onaylanmış kullanıcı oturum jetonu bulunmalıdır.

```http
POST /api/v1/comments
Authorization: Bearer <JWT_TOKEN>
Content-Type: application/json

{
  "menu_id": 1420,
  "content": "Bugünkü çorba oldukça lezzetliydi."
}
```

- Hız Sınırı: Kullanıcı veya IP başına dakikada en fazla 5 yorum.


## 3. Şehir Uç Noktaları

### Aktif Şehirleri Listele
Sistemde aktif olarak taranan ve menüsü bulunan illeri döner. Herkese açıktır ve önbelleğe alınır.

```http
GET /api/v1/public/cities
```

#### Örnek Yanıt (`200 OK`)
```json
[
  {
    "id": 34,
    "name": "İstanbul",
    "slug": "istanbul",
    "has_celiac": true
  },
  {
    "id": 6,
    "name": "Ankara",
    "slug": "ankara",
    "has_celiac": false
  }
]
```

### Konum ve IP Tabanlı Şehir Tespiti
Cloudflare IP başlığından (`CF-IPCity`) ziyaretçinin bulunduğu ili tespit eder. Eşleşme yoksa varsayılan şehri döner.

```http
GET /api/v1/public/cities/detect
```


## 4. Site Haritası ve Dizin Uç Noktaları

Bu uç noktalar arama motoru indekslemesi, takvim gezinimi ve arşiv sayfaları için hafif veri sağlar.

### Menü Bulunan Aylar
Arşivde menü kaydı bulunan tüm ayları listeler (`YYYY-MM`).

```http
GET /api/v1/menus/months
```

### Aylık Menü Günleri Dizini
Belirtilen aydaki tüm onaylı günleri ve şehir adlarını yemek detaylarını dahil etmeden döner.

```http
GET /api/v1/menus/days?month=YYYY-MM
```

> [!NOTE]
> Açık okuma uç noktaları anahtarsızdır; yanıtlar `X-Attribution-Required: https://kepce.org` başlığını içerir. Eski `/api/v1/public/menus/{months,days,index,today/:city,:id}` ve `/api/v1/cities*` yolları 1 Şubat 2027 tarihine kadar `308 Permanent Redirect`, `Deprecation: true` ve `Sunset` başlıklarıyla kanonik yollara yönlendirilir, bu tarihten sonra `410 Gone` yanıtına geçer.
