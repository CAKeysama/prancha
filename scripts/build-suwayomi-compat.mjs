// Gera crates/prancha-core/suwayomi-compat/prancha-compat.jar, as classes do Android que o Prancha acrescenta ao Suwayomi.
// Uso: node scripts/build-suwayomi-compat.mjs   (precisa de um JDK 17 ou mais novo: javac e jar)
//
// O Suwayomi traz várias classes do Android só como "casca" (todo método lança RuntimeException("Stub!")). O que estiver
// neste jar vem antes do Suwayomi no classpath e substitui a casca. Para compilar sem o Suwayomi (340 MB), as classes
// que o código só cita (Parcel, Parcelable, ULocale) ganham aqui uma assinatura vazia, que não entra no jar.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const DIR = join(ROOT, 'crates', 'prancha-core', 'suwayomi-compat');
const OUT = join(DIR, 'prancha-compat.jar');
// Data fixa: o mesmo código gera o mesmo jar.
const DATE = '2026-01-01T00:00:00Z';

const SIGNATURES = {
  'android/os/Parcelable.java': `package android.os;
public interface Parcelable {
  int describeContents();
  void writeToParcel(Parcel dest, int flags);
  interface Creator<T> { T createFromParcel(Parcel source); T[] newArray(int size); }
}`,
  'android/os/Parcel.java': `package android.os;
public final class Parcel { public String readString() { return null; } public void writeString(String value) {} }`,
  'android/icu/util/ULocale.java': `package android.icu.util;
public final class ULocale {}`,
};

function javaFiles(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? javaFiles(join(dir, entry.name)) : entry.name.endsWith('.java') ? [join(dir, entry.name)] : [],
  );
}

const work = mkdtempSync(join(tmpdir(), 'prancha-compat-'));
try {
  const signatures = join(work, 'assinaturas');
  for (const [file, text] of Object.entries(SIGNATURES)) {
    mkdirSync(dirname(join(signatures, file)), { recursive: true });
    writeFileSync(join(signatures, file), text);
  }
  const signatureClasses = join(work, 'assinaturas-classes');
  execFileSync('javac', ['-nowarn', '--release', '8', '-d', signatureClasses, ...javaFiles(signatures)], { stdio: 'inherit' });
  const classes = join(work, 'classes');
  execFileSync('javac', ['-nowarn', '--release', '8', '-encoding', 'UTF-8', '-cp', signatureClasses, '-d', classes, ...javaFiles(join(DIR, 'src'))], { stdio: 'inherit' });
  rmSync(OUT, { force: true });
  execFileSync('jar', ['--create', `--date=${DATE}`, '--no-manifest', '--file', OUT, '-C', classes, '.'], { stdio: 'inherit' });
  console.log(`Gerado ${relative(ROOT, OUT)}`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
