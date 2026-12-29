//! Las voces que trae el modelo y cuál le toca a cada texto

use pokka_core::language;
use serde_json::{Value, json};

pub struct Voice {
    /// Como se llama su archivo: no se puede cambiar
    pub id: &'static str,
    pub language: &'static str,
    /// De qué país, cuando el modelo distingue
    pub variety: Option<&'static str>,
    pub woman: bool,
    /// La nota en la que habla, para el efecto Núcleo: la que da `tuner::center` al oírle un párrafo. Va fija porque
    /// medida en cada frase saltaría de una a otra.
    pub center: f64,
    pub size: u64,
    pub sha256: &'static str,
}

const fn voice(id: &'static str, language: &'static str, woman: bool, center: f64, size: u64, sha256: &'static str) -> Voice {
    Voice { id, language, variety: None, woman, center, size, sha256 }
}

const fn from(variety: &'static str, voice: Voice) -> Voice {
    Voice { variety: Some(variety), ..voice }
}

/// En cada idioma, la primera es la que se propone. No están ni el chino ni el japonés: sin un diccionario
/// aparte, el modelo no sabe cómo se leen sus letras.
pub const VOICES: [Voice; 20] = [
    from("en-US", voice("en-us-m2", "en", false, 45.0, 8_616, "602350dde103ab48ba053445220bbbf92c23f1a3854cf4f312ee56c93b738247")),
    from("en-US", voice("en-us-f", "en", true, 56.0, 8_608, "be449ded6dae9556589dde9accdc56328596982e68df619246ee73a526fd2989")),
    from("en-GB", voice("en-gb-m2", "en", false, 47.0, 8_608, "151a3a720d9350896836b28ef1ecafd3e61956b8bc072d43d31fbe1b6c9925b1")),
    from("en-GB", voice("en-gb-f", "en", true, 54.0, 8_608, "a751f195ef83bce4785d766a00def0a60134a8dc4699115de21ad01098ae3497")),
    voice("es-m", "es", false, 50.0, 8_624, "9ab9640f3fac9adf05f9907c8b01f0c81a928f1fac09db6e4378f669cabfc6f1"),
    voice("es", "es", true, 56.0, 8_624, "287ce6401fcf41cd360a6396a89200ef327c99a036b8200f37f299bf1df0113c"),
    voice("fr", "fr", true, 55.0, 8_056, "a58e1569d61615b6ee6ae48aa056803d665b25b8410e0bbcf7aaa403a100d006"),
    voice("de", "de", false, 47.0, 8_064, "ae3b7cd063d6e46017d70959df4f44ddc490850fa3519c76105e3f3490f08949"),
    voice("it", "it", true, 57.0, 8_616, "679f524fe0769eb3428b3fc3ad2fe53ce3591c514bb44804a65a704597390140"),
    voice("pt", "pt", false, 49.0, 8_624, "aa40e47ef166b881b024610d92178f53052787a0915748ae0533231f1c4d0fee"),
    voice("ru", "ru", false, 40.0, 8_616, "dfd2c49b874690cab695c092841577facddf1063d36a2c009642852f34d17783"),
    voice("ru-f", "ru", true, 57.0, 8_624, "2f5ef3e780ac2237c9b8bbee7a078979db67bf267f956a0d16363f615a2fd3c6"),
    voice("uk", "uk", true, 56.0, 8_584, "535c1d68a21f67aa22550fc5009871597b36f57b7b258ac15d2e036ee54f4099"),
    voice("cs", "cs", true, 52.0, 8_600, "5d13434450fb7aec5ecc6e247b5f42595e785e9e1e0914864de981dba593e779"),
    from("ar-MSA", voice("ar", "ar", true, 57.0, 8_624, "7cd2e8bf1fd64ee7e47c80219743727228f167bb92a3137eaad19eb292c3b87d")),
    voice("fa", "fa", true, 57.0, 8_568, "a833a0831d6aead58444c5a7dd1129a2ea5dec3543ac988719a14bff5df32ee4"),
    voice("hi", "hi", true, 49.0, 8_592, "143362e6ece2635639f54adcc57bd1920c9fe2497087d3bccb70d70b7a67762b"),
    voice("hi-m", "hi", false, 47.0, 8_584, "e64ce90eedf07c4950ccc3dd25dc087e1619e18a4f05e0ba82c3fad12e0a6d56"),
    voice("ko-f", "ko", true, 55.0, 7_344, "92e967f29a475d6794d9d37f1828f2fa189dc04b0da66957182defb7d3fd5459"),
    voice("ko", "ko", false, 46.0, 8_616, "25680205d3c3cdc4ff418db7b933719a036a5147e675441df437c59316688881"),
];

/// Con menos letras que estas, el idioma se puede confundir
const SHORT: usize = 60;

impl Voice {
    pub fn find(id: &str) -> Option<&'static Self> {
        VOICES.iter().find(|v| v.id == id)
    }

    pub fn card(&self) -> Value {
        json!({ "id": self.id, "language": self.language, "variety": self.variety, "woman": self.woman, "sample": self.sample() })
    }

    /// Lo que dice al probarla, en su idioma
    fn sample(&self) -> &'static str {
        match self.language {
            "es" => "Hola. Cuando un agente termine, te leeré su respuesta con esta voz.",
            "fr" => "Bonjour. Quand un agent aura terminé, je te lirai sa réponse avec cette voix.",
            "de" => "Hallo. Wenn ein Agent fertig ist, lese ich dir seine Antwort mit dieser Stimme vor.",
            "it" => "Ciao. Quando un agente avrà finito, ti leggerò la sua risposta con questa voce.",
            "pt" => "Olá. Quando um agente terminar, vou ler a resposta dele com esta voz.",
            "ru" => "Привет. Когда агент закончит, я прочитаю тебе его ответ этим голосом.",
            "uk" => "Привіт. Коли агент закінчить, я прочитаю тобі його відповідь цим голосом.",
            "cs" => "Ahoj. Až agent skončí, přečtu ti jeho odpověď tímto hlasem.",
            "ar" => "مرحبًا. عندما ينتهي الوكيل، سأقرأ لك إجابته بهذا الصوت.",
            "fa" => "سلام. وقتی کار دستیار تمام شود، پاسخش را با این صدا برایت می‌خوانم.",
            "hi" => "नमस्ते। जब कोई एजेंट अपना काम पूरा करेगा, तो उसका जवाब इसी आवाज़ में सुनाई देगा।",
            "ko" => "안녕하세요. 에이전트가 작업을 마치면 이 목소리로 답변을 읽어 드릴게요.",
            _ => "Hi there. When an agent finishes, I'll read you its answer in this voice.",
        }
    }

    /// La que lee este texto. Si no está en el idioma de la elegida, la que más se le parezca del suyo.
    pub fn reading(&'static self, text: &str) -> Result<&'static Self, String> {
        let Some(spoken) = language::detect(text).filter(|spoken| *spoken != self.language) else { return Ok(self) };
        // «Listo.» puede ser español o italiano, y «Abre mod.rs», inglés: ante la duda, la que ha elegido la persona
        let short = text.chars().filter(|c| c.is_alphabetic()).count() < SHORT;
        if short && text.chars().any(|c| c.is_ascii_alphabetic()) {
            return Ok(self);
        }
        let own = || VOICES.iter().filter(|v| v.language == spoken);
        own().find(|v| v.woman == self.woman).or_else(|| own().next()).ok_or_else(|| "Todavía no hay voz para este idioma.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_voces_cuadran() {
        for (i, v) in VOICES.iter().enumerate() {
            assert!(VOICES[..i].iter().all(|other| other.id != v.id), "{}: repetida", v.id);
            assert!(v.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && v.sha256.len() == 64 && v.size > 0, "{}", v.id);
            assert!((36.0..72.0).contains(&v.center) && v.center.fract() == 0.0, "{}", v.id);
        }
    }

    #[test]
    fn al_probar_una_voz_se_oye_esa_y_no_otra() {
        for v in &VOICES {
            assert_eq!(v.reading(v.sample()).map(|v| v.id), Ok(v.id));
        }
    }

    #[test]
    fn cada_texto_lo_lee_una_voz_de_su_idioma() {
        let read = |chosen: &str, text: &str| Voice::find(chosen).unwrap().reading(text).map(|v| v.id);
        let spanish = "Ya está. He cambiado el botón de sitio y he pasado todas las pruebas, que siguen en verde.";
        let english = "Done. I moved the button and ran the whole test suite, and everything still passes.";
        let german = "Fertig. Ich habe den Knopf verschoben und alle Tests laufen lassen, und alles ist weiterhin grün.";
        assert_eq!(read("es-m", spanish), Ok("es-m"));
        assert_eq!(read("es-m", english), Ok("en-us-m2"));
        assert_eq!(read("es", english), Ok("en-us-f"));
        assert_eq!(read("en-gb-f", spanish), Ok("es"));
        assert_eq!(read("es", german), Ok("de"), "si no hay una como la elegida, la que haya");
        // Con muy poco texto, la elegida
        for text in ["Listo.", "Vale, hecho.", "Hecho. ¿Algo más?", "Abre mod.rs.", "OK", "42", ""] {
            assert_eq!(read("es-m", text), Ok("es-m"), "{text}");
        }
        assert_eq!(read("es-m", "Готово, всё работает."), Ok("ru"), "otras letras no se confunden");
        assert!(read("es-m", "完成了。我把按钮移到了右边,所有测试都通过了,没有任何问题。").is_err());
    }
}
