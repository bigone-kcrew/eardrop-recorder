import unittest

from eardrop_pc.diar.base import Turn
from eardrop_pc.diar.none import NoDiarizer
from eardrop_pc.merge import Utterance, assign_speakers
from eardrop_pc.stt.base import Segment


class MergeTest(unittest.TestCase):
    def test_max_overlap_wins(self):
        segs = [Segment(0, 10, "a")]
        turns = [Turn(0, 3, 1), Turn(3, 10, 2)]
        self.assertEqual(assign_speakers(segs, turns),
                         [Utterance(0, 10, 2, "a")])

    def test_no_turns_gives_none_speakers(self):
        segs = [Segment(0, 1, "a"), Segment(5, 6, "b")]
        out = assign_speakers(segs, [])
        self.assertEqual([u.speaker for u in out], [None, None])

    def test_adjacent_same_speaker_merged(self):
        segs = [Segment(0, 2, "안녕"), Segment(3.5, 5, "하세요")]
        out = assign_speakers(segs, [Turn(0, 5, 1)])
        self.assertEqual(out, [Utterance(0, 5, 1, "안녕 하세요")])

    def test_gap_over_1_5s_not_merged(self):
        segs = [Segment(0, 2, "a"), Segment(3.6, 5, "b")]
        out = assign_speakers(segs, [Turn(0, 5, 1)])
        self.assertEqual(len(out), 2)

    def test_tie_goes_to_lowest_speaker(self):
        out = assign_speakers([Segment(0, 2, "a")], [Turn(0, 1, 5), Turn(1, 2, 3)])
        self.assertEqual(out[0].speaker, 3)

    def test_no_overlap_uses_previous_speaker(self):
        segs = [Segment(0, 1, "a"), Segment(10, 11, "b"), Segment(30, 31, "c")]
        out = assign_speakers(segs, [Turn(0, 1, 2), Turn(5, 6, 4)])
        self.assertEqual([u.speaker for u in out], [2, 2, 2])
        # first segment without overlap and no previous -> None
        out = assign_speakers([Segment(0, 1, "a")], [Turn(5, 6, 4)])
        self.assertEqual(out[0].speaker, None)

    def test_unsorted_inputs(self):
        segs = [Segment(5, 6, "b"), Segment(0, 1, "a")]
        turns = [Turn(4, 7, 2), Turn(0, 2, 1)]
        out = assign_speakers(segs, turns)
        self.assertEqual(out, [Utterance(0, 1, 1, "a"), Utterance(5, 6, 2, "b")])

    def test_empty_segments_returns_empty_list(self):
        self.assertEqual(assign_speakers([], [Turn(0, 1, 1)]), [])

    def test_none_does_not_merge_with_speaker_but_merges_with_none(self):
        segs = [Segment(0, 1, "a"), Segment(1, 2, "b")]
        out = assign_speakers(segs, [])
        self.assertEqual(out, [Utterance(0, 2, None, "a b")])

    def test_no_diarizer_returns_empty(self):
        calls = []
        self.assertEqual(NoDiarizer().diarize("x.wav", calls.append, lambda: False), [])
        self.assertEqual(calls, [1.0])


if __name__ == "__main__":
    unittest.main()
