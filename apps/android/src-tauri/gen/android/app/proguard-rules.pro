# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# O verificador de certificados do núcleo chama estas classes pela JNI.
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }

# A verificação de capítulos novos chama o Rust por este nome (Java_app_prancha_PranchaNative_checkFollowing).
-keep class app.prancha.PranchaNative { *; }
# E o Rust chama as extensões por aqui, também pelo nome (crates/prancha-app/src/android.rs).
-keep class app.prancha.MihonBackground { *; }

# O WorkManager (verificação em segundo plano) cria o banco dele pelo construtor vazio, por reflexão: sem ele, o app fecha
# ao abrir ("NoSuchMethodException: androidx.work.impl.WorkDatabase_Impl.<init>"). E cria cada tarefa pelo construtor
# (Context, WorkerParameters), como o FollowWorker.
-keep class * extends androidx.room.RoomDatabase { <init>(); }
-keep class * extends androidx.work.ListenableWorker { <init>(android.content.Context, androidx.work.WorkerParameters); }
-keep class * extends androidx.work.InputMerger { <init>(); }
