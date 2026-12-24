# As extensões do Mihon são carregadas depois, de outro arquivo, e chamam estas classes pelo nome: nada aqui pode ser
# removido ou renomeado na versão de release.
-keep class eu.kanade.tachiyomi.** { *; }
-keep class mihon.core.** { *; }
-keep class tachiyomi.core.** { *; }
-keep class okhttp3.** { *; }
-keep class okio.** { *; }
-keep class org.jsoup.** { *; }
-keep class rx.** { *; }
-keep class uy.kohesive.injekt.** { *; }
-keep class kotlin.** { *; }
-keep class kotlinx.** { *; }
-keep class app.cash.quickjs.** { *; }
-keep class androidx.preference.** { *; }
# A descompressão zstd do OkHttp acha os campos destas classes pelo nome, pela JNI: renomeadas, o app cai na primeira
# resposta zstd. E as extensões usam o OkioZstd ao buscar filtros. Como no Mihon.
-keep class com.squareup.zstd.** { *; }
# O Injekt lê o tipo genérico das subclasses de FullTypeReference: sem a assinatura, MihonExtensions.init falha
# ("TypeReference constructed without actual type information") e o app fecha ao abrir. Como no Mihon.
-keep,allowshrinking class * extends uy.kohesive.injekt.api.FullTypeReference
-dontwarn okhttp3.**
-dontwarn org.jsoup.**
-dontwarn rx.**
-dontwarn uy.kohesive.injekt.**
-dontwarn kotlinx.**
-dontwarn org.brotli.**
-dontwarn com.squareup.zstd.**
