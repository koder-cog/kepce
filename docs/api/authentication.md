# Erişim ve İstek Sınırları

Kepçe okuma uç noktaları API anahtarı gerektirmez; tarayıcı ve doğrulanabilir dış istemcilere herkese açıktır.

## 1. Açık API Politikası (`GET / HEAD`)

Okuma uç noktaları (`/api/v1/menus*`, `/api/v1/public/*`, `/api/v1/cities*`, `/api/v1/pricing*`, `/api/v1/statistics*`, `/api/v1/status*`) anahtarsız çalışır.

- **Doğrulanabilir İstemci (`30 istek / saat`):** `User-Agent` başlığında proje URL'si (`http://`/`https://`), e-posta adresi (`@`) veya tanınmış entegrasyon kimliği bulunduran uygulamalar ve botlar saatte 30 isteğe kadar sorgu gönderebilir.
- **Kimliksiz İstemci (`6 istek / saat`):** İletişim bilgisi taşımayan çıplak CLI araçları veya kimliksiz botlar saatte 6 istekle sınırlandırılır.
- **Ani Yük Koruması (SpikeArrest):** Tüm dış IP'ler saniyede en fazla 10 istekle sınırlandırılır.
- **Zorunlu Atıf:** Her açık yanıt `X-Attribution-Required: https://kepce.org` başlığını taşır. Dış projelerde görünür biçimde `kepce.org` kaynağına bağlantı verilmelidir.

## 2. Kullanıcı İşlemleri ve Oturum Doğrulama

Menüye oy verme, yorum yapma veya profil yönetimi gibi kullanıcı bazlı işlemler için oturum açma gerekir.

- Tarayıcılar `POST /api/v1/auth/login` veya `/register` üzerinden `HttpOnly` `kepce_token` çerezi alır (`credentials: "include"`).
- Tarayıcı dışı istemciler `Authorization: Bearer <JWT_TOKEN>` başlığı kullanabilir.
- Dakikalık kullanıcı sınırları: dakikada en fazla 10 oy ve 5 yorum.

## 3. Hız Sınırları ve Kota Aşımı

Kota aşıldığında API `429 Too Many Requests` ve `Retry-After` başlığı döner:

```http
HTTP/1.1 429 Too Many Requests
Content-Type: application/json
Retry-After: 30

{
  "error": "too_many_requests",
  "retry_after_seconds": 30,
  "message": "Hız sınırını aştınız. Lütfen 30 saniye sonra tekrar deneyin.",
  "rehber": "Otomatik veri çekimi için User-Agent başlığında iletişim bilgisi paylaşın ve kepce.org kaynağına atıf verin: https://kepce.org/api"
}
```
