import Product
import Candidates

namespace Occura.Axes
open Product Candidates

/-- Selected values accessed by zero-based indices. Values outside the
    axis lengths are immaterial, including for an empty product. -/
structure Table where
  p : Shape
  day : Nat → Int
  hour : Nat → Int
  minute : Nat → Int
  second : Nat → Int

def tick (a : Table) (x : Slot) :=
  a.day x.day * 86400 + a.hour x.hour * 3600 + a.minute x.minute * 60 + a.second x.second

def ticks (a : Table) :=
  (List.range (size a.p)).map (fun i => tick a (decode a.p i))

def increasing (f : Nat → Int) (n : Nat) :=
  ∀ i j, i < j → j < n → f i < f j

def ordered (a : Table) :=
  increasing a.day a.p.days ∧ increasing a.hour a.p.hours ∧
  increasing a.minute a.p.minutes ∧ increasing a.second a.p.seconds

def clock (h m s : Int) :=
  0 ≤ h ∧ h < 24 ∧ 0 ≤ m ∧ m < 60 ∧ 0 ≤ s ∧ s < 60

def bounded (a : Table) :=
  ∀ x, valid a.p x → clock (a.hour x.hour) (a.minute x.minute) (a.second x.second)

theorem member (a : Table) (t : Int) :
    t ∈ ticks a ↔ ∃ x, valid a.p x ∧ tick a x = t := by
  simp only [ticks,List.mem_map,List.mem_range]
  constructor
  · rintro ⟨i,hi,rfl⟩
    exact ⟨_,decode_valid _ _ hi,rfl⟩
  · rintro ⟨x,hx,rfl⟩
    exact ⟨_,rank_valid _ _ hx,by rw [decode_rank _ _ hx]⟩

theorem strict (a : Table) (ord : ordered a) (bd : bounded a) :
    (ticks a).Pairwise (· < ·) := by
  rw [ticks,List.pairwise_map]
  apply List.pairwise_lt_range.imp_of_mem
  intro i j hi hj lt
  have hx := decode_valid _ _ (List.mem_range.mp hi : i < size a.p)
  have hy := decode_valid _ _ (List.mem_range.mp hj : j < size a.p)
  have before := (rank_order _ _ _ hx hy).mp (by simp only [rank_decode,lt])
  have step (x y : Slot) (vx : valid a.p x) (vy : valid a.p y) (e : earlier x y) :
      tick a x < tick a y := by
    obtain ⟨d,h,m,s⟩ := ord
    obtain ⟨yd,yh,ym,ys⟩ := vy
    have cx := bd x vx
    have cy := bd y ⟨yd,yh,ym,ys⟩
    unfold tick
    unfold clock at cx cy
    rcases e with l|⟨ed,l|⟨eh,l|⟨em,l⟩⟩⟩
    · have := d _ _ l yd
      omega
    · rw [ed]
      have := h _ _ l yh
      omega
    · rw [ed,eh]
      have := m _ _ l ym
      omega
    · rw [ed,eh,em]
      have := s _ _ l ys
      omega
  exact step _ _ hx hy before

def contains (f : Nat → Int) (n : Nat) (v : Int) := ∃ i < n, f i = v

def includes (a : Table) (t : Int) :=
  contains a.day a.p.days (t / 86400) ∧
  contains a.hour a.p.hours (t / 3600 % 24) ∧
  contains a.minute a.p.minutes (t / 60 % 60) ∧
  contains a.second a.p.seconds (t % 60)

theorem components (a : Table) (bd : bounded a) (t : Int) :
    t ∈ ticks a ↔ includes a t := by
  rw [member]
  constructor
  · rintro ⟨x,v,rfl⟩
    have c := bd x v
    unfold clock at c
    obtain ⟨d,h,m,s⟩ := v
    unfold tick
    exact ⟨⟨_,d,by omega⟩,⟨_,h,by omega⟩,⟨_,m,by omega⟩,⟨_,s,by omega⟩⟩
  · rintro ⟨⟨d,hd,ed⟩,⟨h,hh,eh⟩,⟨m,hm,em⟩,⟨s,hs,es⟩⟩
    refine ⟨⟨d,h,m,s⟩,⟨hd,hh,hm,hs⟩,?_⟩
    simp only [tick,ed,eh,em,es]
    omega

/-- Each field has its own selector contract. The window can only
    restrict the clock when it spans less than a whole day. -/
structure Selected (a : Table) (r : Selectors) (seed lo hi : Int) : Prop where
  days : ∀ d, contains a.day a.p.days d ↔
    lo / 86400 ≤ d ∧ d ≤ (hi-1) / 86400 ∧ 0 ≤ d ∧ d < 3652059 ∧ dates r (seed / 86400) d
  hours : ∀ h, contains a.hour a.p.hours h ↔
    field r.hours (r.freq != .secondly && r.freq != .minutely && r.freq != .hourly)
      (seed / 3600 % 24) h ∧ (hi-lo ≥ 86400 ∨ h = lo / 3600 % 24)
  minutes : ∀ m, contains a.minute a.p.minutes m ↔
    field r.minutes (r.freq != .secondly && r.freq != .minutely)
      (seed / 60 % 60) m ∧ (hi-lo ≥ 3600 ∨ m = lo / 60 % 60)
  seconds : ∀ s, contains a.second a.p.seconds s ↔
    field r.seconds (r.freq != .secondly) (seed % 60) s ∧ (hi-lo ≥ 60 ∨ s = lo % 60)

def aligned (lo hi : Int) :=
  (lo % 86400 = 0 ∧ hi % 86400 = 0) ∨ (lo % 3600 = 0 ∧ hi = lo+3600) ∨
  (lo % 60 = 0 ∧ hi = lo+60) ∨ hi = lo+1

theorem window (lo hi t : Int) (h : aligned lo hi) :
    (lo / 86400 ≤ t / 86400 ∧ t / 86400 ≤ (hi-1) / 86400 ∧
    (hi-lo ≥ 86400 ∨ t / 3600 % 24 = lo / 3600 % 24) ∧
    (hi-lo ≥ 3600 ∨ t / 60 % 60 = lo / 60 % 60) ∧
    (hi-lo ≥ 60 ∨ t % 60 = lo % 60)) ↔ (lo ≤ t ∧ t < hi) := by
  rcases h with h|h|h|h <;> omega

theorem enumeration (a : Table) (r : Selectors) (seed lo hi : Int)
    (ord : ordered a) (bd : bounded a) (al : aligned lo hi)
    (sel : Selected a r seed lo hi) :
    ticks a = slots r seed lo hi := by
  have left := strict a ord bd
  have right := Candidates.strict r seed lo hi
  apply List.Perm.eq_of_pairwise (by intros; omega) left right
  apply (List.perm_ext_iff_of_nodup (left.imp (by intros; omega))
    (right.imp (by intros; omega))).mpr
  intro t
  rw [components a bd, membership]
  unfold includes accepts
  rw [sel.days,sel.hours,sel.minutes,sel.seconds]
  have w := window lo hi t al
  constructor
  · rintro ⟨⟨d,e,l,u,v⟩,⟨f,h⟩,⟨g,m⟩,⟨k,s⟩⟩
    obtain ⟨i,j⟩ := w.mp ⟨d,e,h,m,s⟩
    exact ⟨i,j,by omega,by omega,v,f,g,k⟩
  · rintro ⟨i,j,l,u,v,f,g,k⟩
    obtain ⟨d,e,h,m,s⟩ := w.mpr ⟨i,j⟩
    exact ⟨⟨d,e,by omega,by omega,v⟩,⟨f,h⟩,⟨g,m⟩,⟨k,s⟩⟩

theorem aligned_bounds (r : Selectors) (seed step : Int) (i : Nat) :
    let b := bounds r seed step i
    aligned b.1 b.2 := by
  unfold bounds
  cases Civil.civil (seed/86400) with
  | mk y date =>
    obtain ⟨m,d⟩ := date
    cases r.freq <;> dsimp only [aligned,monthStart]
    · exact .inr (.inr (.inr rfl))
    · exact .inr (.inr (.inl ⟨by omega,rfl⟩))
    · exact .inr (.inl ⟨by omega,rfl⟩)
    all_goals left; constructor <;> omega

theorem positioned (a : Table) (r : Selectors) (seed step : Int) (i : Nat)
    (ps : List Int) (ord : ordered a) (bd : bounded a)
    (sel : Selected a r seed (bounds r seed step i).1 (bounds r seed step i).2) :
    Denotation.select ps (ticks a) = Denotation.select ps (period r seed step i) := by
  rw [enumeration a r seed _ _ ord bd (aligned_bounds r seed step i) sel]
  rfl

/-- Contract of a clock field read. The second component is the
    remaining rank passed to the next larger clock unit. -/
def digit (take : Nat → Int × Nat) (axis : Nat → Int) (width : Nat) :=
  ∀ i < 31622400, take i = (axis (i % width), i / width)

def project (day : Nat → Int) (hour minute second : Nat → Int × Nat) (i : Nat) :=
  let (s,j) := second i
  let (m,k) := minute j
  let (h,d) := hour k
  day d * 86400 + h * 3600 + m * 60 + s

theorem projection (a : Table) (hour minute second : Nat → Int × Nat)
    (h : digit hour a.hour a.p.hours) (m : digit minute a.minute a.p.minutes)
    (s : digit second a.second a.p.seconds) (cap : size a.p ≤ 31622400)
    (i : Nat) (hi : i < size a.p) :
    project a.day hour minute second i = tick a (decode a.p i) := by
  have h₀ := Nat.lt_of_lt_of_le hi cap
  have h₁ := Nat.lt_of_le_of_lt (Nat.div_le_self i a.p.seconds) h₀
  have h₂ := Nat.lt_of_le_of_lt (Nat.div_le_self _ a.p.minutes) h₁
  simp [project,s _ h₀,m _ h₁,h _ h₂,tick,decode]

theorem projection_order (a : Table) (hour minute second : Nat → Int × Nat)
    (h : digit hour a.hour a.p.hours) (m : digit minute a.minute a.p.minutes)
    (s : digit second a.second a.p.seconds) (cap : size a.p ≤ 31622400)
    (ord : ordered a) (bd : bounded a) :
    increasing (project a.day hour minute second) (size a.p) := by
  intro i j lt hj
  have hi := Nat.lt_trans lt hj
  have sorted := strict a ord bd
  unfold ticks at sorted
  rw [List.pairwise_map] at sorted
  rw [projection a _ _ _ h m s cap i hi,projection a _ _ _ h m s cap j hj]
  have pair := List.pairwise_iff_getElem.mp sorted i j (by simpa) (by simpa) lt
  simpa using pair

/-- Preconditions and result of the Rust projection harness, expressed
    without any division in its inputs. -/
def projectionTrace (i j k d len : Nat) (day h m s t : Int) :=
  i < 31622400 ∧ j ≤ i ∧ k ≤ j ∧ d ≤ k ∧ d < len ∧ len ≤ 366 ∧
  0 ≤ day ∧ day < 3652059 ∧ clock h m s ∧
  t = ((day * 24 + h) * 60 + m) * 60 + s ∧ 0 ≤ t ∧ t < 315537897600

theorem decoder_trace (a : Table) (bd : bounded a)
    (days : ∀ d < a.p.days, 0 ≤ a.day d ∧ a.day d < 3652059)
    (nd : a.p.days ≤ 366) (nh : a.p.hours ≤ 24)
    (nm : a.p.minutes ≤ 60) (ns : a.p.seconds ≤ 60)
    (i : Nat) (hi : i < size a.p) :
    let x := decode a.p i
    projectionTrace i (i / a.p.seconds) (i / a.p.seconds / a.p.minutes)
      x.day a.p.days (a.day x.day) (a.hour x.hour) (a.minute x.minute)
      (a.second x.second) (tick a x) := by
  let x := decode a.p i
  have validSlot : valid a.p x := decode_valid a.p i hi
  have civil := days x.day validSlot.1
  have time := bd x validSlot
  refine ⟨Nat.lt_of_lt_of_le hi (capacity _ nd nh nm ns).1,
    Nat.div_le_self _ _,Nat.div_le_self _ _,Nat.div_le_self _ _,validSlot.1,nd,
    civil.1,civil.2,time,?_⟩
  change tick a x = _ ∧ 0 ≤ tick a x ∧ tick a x < _
  unfold tick
  unfold clock at time
  unfold x at *
  omega

/-- The six observations shared by the clock and projection harnesses. -/
structure Reads where
  j : Nat
  k : Nat
  d : Nat
  h : Int
  m : Int
  s : Int

def clockContract (a : Table) (read : Nat → Reads) :=
  ∀ i < size a.p, let x := decode a.p i
    read i = ⟨i / a.p.seconds, i / a.p.seconds / a.p.minutes, x.day,
      a.hour x.hour, a.minute x.minute, a.second x.second⟩

/-- The caller must handle even traces that could not arise from division.
    Its guarantee is needed only for civil inputs and in-range day indices. -/
def callerContract (a : Table) (run : Nat → Reads → Int) :=
  ∀ i x, i < 31622400 → x.j ≤ i → x.k ≤ x.j → x.d ≤ x.k →
    x.d < a.p.days → a.p.days ≤ 366 →
    0 ≤ a.day x.d → a.day x.d < 3652059 → clock x.h x.m x.s →
    run i x = a.day x.d * 86400 + x.h * 3600 + x.m * 60 + x.s ∧
    0 ≤ run i x ∧ run i x < 315537897600

theorem compose_reads (a : Table) (read : Nat → Reads) (run : Nat → Reads → Int)
    (reads : clockContract a read) (caller : callerContract a run)
    (bd : bounded a) (days : ∀ d < a.p.days, 0 ≤ a.day d ∧ a.day d < 3652059)
    (nd : a.p.days ≤ 366) (nh : a.p.hours ≤ 24)
    (nm : a.p.minutes ≤ 60) (ns : a.p.seconds ≤ 60) (i : Nat) (hi : i < size a.p) :
    run i (read i) = tick a (decode a.p i) ∧
      0 ≤ run i (read i) ∧ run i (read i) < 315537897600 := by
  obtain ⟨cap,j,k,d,len,limit,lo,hiDay,time,_⟩ :=
    decoder_trace a bd days nd nh nm ns i hi
  rw [reads i hi]
  exact caller i _ cap j k d len limit lo hiDay time

theorem composed_period (a : Table) (read : Nat → Reads) (run : Nat → Reads → Int)
    (reads : clockContract a read) (caller : callerContract a run)
    (r : Selectors) (seed step : Int) (n : Nat) (ps : List Int)
    (ord : ordered a) (bd : bounded a)
    (sel : Selected a r seed (bounds r seed step n).1 (bounds r seed step n).2)
    (nd : a.p.days ≤ 366) (nh : a.p.hours ≤ 24)
    (nm : a.p.minutes ≤ 60) (ns : a.p.seconds ≤ 60) :
    let xs := (List.range (size a.p)).map fun i => run i (read i)
    xs = period r seed step n ∧
      Denotation.select ps xs = Denotation.select ps (period r seed step n) := by
  have days : ∀ d < a.p.days, 0 ≤ a.day d ∧ a.day d < 3652059 := by
    intro d hd
    obtain ⟨_,_,lo,hi,_⟩ := (sel.days _).mp ⟨d,hd,rfl⟩
    exact ⟨lo,hi⟩
  have eq : (List.range (size a.p)).map (fun i => run i (read i)) = ticks a := by
    apply List.map_congr_left
    intro i hi
    exact (compose_reads a read run reads caller bd days nd nh nm ns i (List.mem_range.mp hi)).1
  dsimp only
  rw [eq,enumeration a r seed _ _ ord bd (aligned_bounds r seed step n) sel]
  exact ⟨rfl,rfl⟩

end Occura.Axes
