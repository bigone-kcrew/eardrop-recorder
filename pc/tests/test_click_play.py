import unittest
from eardrop_pc.merge import Utterance
from eardrop_pc.minutes.model import Minutes
from eardrop_pc.minutes.render_html import render

class ClickPlayTest(unittest.TestCase):
    def test_click_play_is_optional_and_requires_audio(self):
        def make(audio):
            return Minutes(title='test', mode='meeting', start_iso='', duration_s=2,
                           utterances=[Utterance(1, 2, 1, '발언')], markers=[],
                           speaker_names={}, summary=None, audio_rel=audio)
        without, with_audio = render(make(None)), render(make('audio.wav'))
        self.assertNotIn('id="click-play"', without)
        self.assertIn('type="checkbox" id="click-play"', with_audio)
        self.assertNotIn('id="click-play" checked', with_audio)
        self.assertIn('ev.target.closest(".bubble")', with_audio)
