from rigour.text import metaphone, soundex


def test_metaphone():
    # Whitespace is dropped, not encoded; production callers tokenize first.
    assert metaphone('John Doe') == 'JNT'
    assert metaphone('John') == 'JN'
    assert metaphone('Doe') == 'T'

def test_soundex():
    assert soundex('John Doe') == 'J530'