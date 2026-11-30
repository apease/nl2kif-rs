// The Java side of the parser batch of tools/benchmark.py: the Java NL2KIF's equivalent of
// "nl2kif Parser -b GRAMMAR SHEET SENTENCES OUT". It parses each sentence with two parsers
// (plain, and with the ProcessTypes sheet and --tense now), and writes each reading's score,
// formula, invented terms and head words, the sheet's rejections, and the unknown and
// dropped words, in the same format as the Rust program, so that the two outputs can be
// compared line for line.
//
// Compile it against the Java NL2KIF: javac -cp NL2KIF/build -d CLASSES tools/ParserBatch.java
// Run it: java -cp NL2KIF/build:CLASSES ParserBatch GRAMMAR SHEET SENTENCES OUT
import englishtokif.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

public class ParserBatch {
    public static void main(String[] args) throws Exception {
        if (args.length < 4) {
            System.err.println("usage: ParserBatch GRAMMAR SHEET SENTENCES OUT");
            System.exit(2);
        }
        // the classes' methods are package-private: reached by reflection
        Method load = Class.forName("englishtokif.Main").getDeclaredMethod("loadGrammar", Path.class);
        load.setAccessible(true);
        Object grammar = load.invoke(null, Path.of(args[0]));
        Method sheetLoad = Class.forName("englishtokif.ProcessTypes").getDeclaredMethod("load", Path.class);
        sheetLoad.setAccessible(true);
        Object sheet = sheetLoad.invoke(null, Path.of(args[1]));
        Class<?> parserClass = Class.forName("englishtokif.Parser");
        Constructor<?> make = parserClass.getDeclaredConstructor(grammar.getClass());
        make.setAccessible(true);
        Object plain = make.newInstance(grammar), typed = make.newInstance(grammar);
        call(plain, "maxResults", 10);
        call(typed, "maxResults", 10);
        call(typed, "processTypes", sheet);
        Class<?> tense = Class.forName("englishtokif.Parser$TenseMode");
        call(typed, "tenseMode", tense.getField("NOW").get(null));
        StringBuilder out = new StringBuilder();
        for (String line : Files.readAllLines(Path.of(args[2]))) {
            if (line.isBlank()) continue;
            for (Object parser : new Object[]{plain, typed}) {
                out.append("== ").append(line).append('\n');
                try {
                    for (Object result : (List<?>) call(parser, "parse", line)) {
                        out.append(String.format("%.3f ", (double) field(result, "score"))).append(field(result, "kif")).append(' ')
                           .append(field(result, "unknownTerms")).append(' ')
                           .append(new TreeMap<>((Map<?, ?>) field(result, "heads"))).append('\n');
                    }
                    for (Object rejection : (List<?>) call(parser, "rejections")) out.append("  rej ").append(rejection).append('\n');
                    out.append("  unk ").append(call(parser, "unknownWords")).append(" drop ").append(call(parser, "droppedTerms")).append('\n');
                } catch (InvocationTargetException error) {
                    out.append("EXC ").append(error.getCause()).append('\n');
                }
            }
        }
        Files.writeString(Path.of(args[3]), out.toString());
    }

    /** Call a method by name with arguments (the first method of that name and arity). */
    static Object call(Object target, String name, Object... args) throws Exception {
        for (Method method : target.getClass().getDeclaredMethods()) {
            if (method.getName().equals(name) && method.getParameterCount() == args.length) {
                method.setAccessible(true);
                return method.invoke(target, args);
            }
        }
        throw new NoSuchMethodException(name);
    }

    /** A field's value by name. */
    static Object field(Object target, String name) throws Exception {
        Field field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        return field.get(target);
    }
}
