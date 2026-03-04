namespace CSMNLean

/-- MIDI notes are bytes 0..255, but musical MIDI is 0..127. -/
def midi_ok (m : Nat) : Prop := m ≤ 127

/-- Pitch class index is MIDI mod 12. -/
def pitchClass (m : Nat) : Nat := m % 12

theorem pitchClass_lt_12 (m : Nat) : pitchClass m < 12 := by
  unfold pitchClass
  exact Nat.mod_lt _ (by decide)

/-- Interval class consistency: (m % 12) is in [0,11]. -/
theorem pitchClass_bounds (m : Nat) : pitchClass m ≤ 11 := by
  have h : pitchClass m < 12 := pitchClass_lt_12 m
  exact Nat.lt_of_lt_of_le h (by decide)

end CSMNLean
