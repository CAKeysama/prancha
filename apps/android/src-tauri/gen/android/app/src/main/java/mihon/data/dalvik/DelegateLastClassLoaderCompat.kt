package mihon.data.dalvik

import android.os.Build
import dalvik.system.DelegateLastClassLoader
import dalvik.system.PathClassLoader
import java.net.URL
import java.util.Collections
import java.util.Enumeration

/**
 * Copiado do Mihon (Apache-2.0, app/src/main/java/mihon/data/dalvik/DelegateLastClassLoaderCompat.kt): o carregador
 * das extensões procura cada classe primeiro no sistema, depois na própria extensão e só então no app.
 *
 * As extensões do Keiyoushi trazem cópias próprias de classes que o app também tem, como as interfaces da ponte com o
 * WebView (`org.chromium.support_lib_boundary`), feitas para o androidx.webkit do Mihon. Procurando primeiro no app,
 * a extensão recebia a versão do androidx.webkit do Prancha, sem os métodos que ela chama, e o capítulo não abria
 * ("No interface method getJavaScriptWorld").
 */
@Suppress("FunctionName")
fun DelegateLastClassLoaderCompat(
    dexPath: String,
    librarySearchPath: String?,
    parent: ClassLoader,
): ClassLoader {
    // O ART reconhece o carregador do sistema e mapeia as imagens compiladas para a cadeia de carregadores do app; antes
    // do Android 17 (API 37), uma imagem danificada derruba o app em toda abertura. O ART não reconhece a cópia abaixo.
    return if (Build.VERSION.SDK_INT >= 37) {
        DelegateLastClassLoader(dexPath, librarySearchPath, parent)
    } else {
        DelegateLastPathClassLoader(dexPath, librarySearchPath, parent)
    }
}

/**
 * Um [PathClassLoader] que procura as classes como o [DelegateLastClassLoader]: primeiro o carregador do sistema,
 * depois o próprio caminho e por último o pai.
 */
private class DelegateLastPathClassLoader(
    dexPath: String,
    librarySearchPath: String?,
    parent: ClassLoader,
) : PathClassLoader(dexPath, librarySearchPath, parent) {

    private val bootClassLoader: ClassLoader? = Any::class.java.classLoader

    override fun loadClass(name: String?, resolve: Boolean): Class<*> {
        findLoadedClass(name)?.let { return it }

        if (bootClassLoader != null) {
            try {
                return bootClassLoader.loadClass(name)
            } catch (_: ClassNotFoundException) {}
        }

        val fromSuper = try {
            return findClass(name)
        } catch (e: ClassNotFoundException) {
            e
        }

        return try {
            parent.loadClass(name)
        } catch (_: ClassNotFoundException) {
            throw fromSuper
        }
    }

    override fun getResource(name: String?): URL? {
        return bootClassLoader?.getResource(name)
            ?: findResource(name)
            ?: parent?.getResource(name)
    }

    override fun getResources(name: String?): Enumeration<URL> {
        val resources = buildList {
            bootClassLoader?.getResources(name)?.let { addAll(it.toList()) }
            findResources(name)?.let { addAll(it.toList()) }
            parent?.getResources(name)?.let { addAll(it.toList()) }
        }
        return Collections.enumeration(resources)
    }
}
