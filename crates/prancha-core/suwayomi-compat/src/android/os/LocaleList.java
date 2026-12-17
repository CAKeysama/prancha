package android.os;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;

/**
 * android.os.LocaleList para o Suwayomi no computador.
 *
 * O Suwayomi traz só a "casca" desta classe (do android.jar), em que todo método lança RuntimeException("Stub!").
 * Extensões que chamam LocaleList.getDefault() para montar o cabeçalho Accept-Language (a ToonLivre 1.6.91, por
 * exemplo) falhavam antes de qualquer pedido. O Prancha põe este arquivo antes do Suwayomi no classpath.
 *
 * Escrita para o Prancha, com a mesma API pública da casca. A lista padrão é o Locale padrão da JVM, que é o
 * idioma do sistema, como no Android.
 */
public final class LocaleList implements Parcelable {
    private static final LocaleList EMPTY = new LocaleList();
    private static LocaleList customDefault;

    private final Locale[] list;

    public static final Parcelable.Creator<LocaleList> CREATOR = new Parcelable.Creator<LocaleList>() {
        @Override
        public LocaleList createFromParcel(Parcel source) {
            return forLanguageTags(source.readString());
        }

        @Override
        public LocaleList[] newArray(int size) {
            return new LocaleList[size];
        }
    };

    public LocaleList(Locale... locales) {
        LinkedHashSet<Locale> seen = new LinkedHashSet<>();
        for (Locale locale : locales) {
            if (locale == null) throw new NullPointerException("locale");
            if (!seen.add(locale)) throw new IllegalArgumentException("repeated locale " + locale);
        }
        list = seen.toArray(new Locale[0]);
    }

    public Locale get(int index) { return index >= 0 && index < list.length ? list[index] : null; }
    public boolean isEmpty() { return list.length == 0; }
    public int size() { return list.length; }

    public int indexOf(Locale locale) {
        for (int i = 0; i < list.length; i++) if (list[i].equals(locale)) return i;
        return -1;
    }

    @Override public boolean equals(Object other) { return other instanceof LocaleList && Arrays.equals(list, ((LocaleList) other).list); }
    @Override public int hashCode() { return Arrays.hashCode(list); }
    @Override public String toString() { return "[" + toLanguageTags() + "]"; }
    @Override public int describeContents() { return 0; }
    @Override public void writeToParcel(Parcel dest, int flags) { dest.writeString(toLanguageTags()); }

    public String toLanguageTags() {
        StringBuilder out = new StringBuilder();
        for (Locale locale : list) {
            if (out.length() > 0) out.append(',');
            out.append(locale.toLanguageTag());
        }
        return out.toString();
    }

    public static LocaleList getEmptyLocaleList() { return EMPTY; }

    public static LocaleList forLanguageTags(String tags) {
        if (tags == null || tags.isEmpty()) return EMPTY;
        List<Locale> locales = new ArrayList<>();
        for (String tag : tags.split(",")) {
            Locale locale = Locale.forLanguageTag(tag.trim());
            if (!locales.contains(locale)) locales.add(locale);
        }
        return new LocaleList(locales.toArray(new Locale[0]));
    }

    public static boolean isPseudoLocale(android.icu.util.ULocale locale) { return false; }

    public Locale getFirstMatch(String[] supportedLocales) {
        if (supportedLocales == null || supportedLocales.length == 0) return list.length > 0 ? list[0] : null;
        for (Locale wanted : list) {
            for (String tag : supportedLocales) {
                Locale supported = Locale.forLanguageTag(tag);
                if (supported.getLanguage().equals(wanted.getLanguage())) return supported;
            }
        }
        return Locale.forLanguageTag(supportedLocales[0]);
    }

    public static synchronized LocaleList getDefault() {
        if (customDefault != null) return customDefault;
        return new LocaleList(Locale.getDefault());
    }

    public static LocaleList getAdjustedDefault() { return getDefault(); }

    public static synchronized void setDefault(LocaleList locales) {
        if (locales == null) throw new NullPointerException("locales");
        if (locales.isEmpty()) throw new IllegalArgumentException("locales is empty");
        customDefault = locales;
        Locale.setDefault(locales.get(0));
    }
}
