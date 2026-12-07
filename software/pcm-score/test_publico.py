import unittest
from gerar import gerar

class Geracao(unittest.TestCase):
    def test_obra_independente(self):
        score = gerar(4, 17, "DORIAN")
        self.assertTrue(score["score"]["events"])
        self.assertGreaterEqual(len(score["score"]["parts"]), 1)
        self.assertEqual(score, gerar(4, 17, "DORIAN"))
        self.assertNotEqual(score["score"]["events"], gerar(4, 83, "DORIAN")["score"]["events"])
