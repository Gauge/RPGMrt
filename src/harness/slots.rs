const GIB: u64 = 1 << 30;
const VRAM_RESERVE: u64 = 2 * GIB;
const RAM_FLOOR: u64 = 4 * GIB;
const DEFAULT_RAM_PER_SLOT: u64 = 256 << 20;

/// Resource snapshot for an existing model server. Unknown resource levels
/// leave the caller at one request at a time.
pub struct SlotHardware {
    pub self_host: bool,
    pub on_gpu: bool,
    pub available_vram_bytes: Option<u64>,
    pub total_ram_bytes: Option<u64>,
    pub available_ram_bytes: Option<u64>,
    /// Mid-run signal that concurrent requests have raised latency.
    pub latency_rising: bool,
}

impl SlotHardware {
    pub(crate) fn known_free_ram(&self) -> Option<u64> {
        self.available_ram_bytes
            .zip(self.total_ram_bytes)
            .map(|(free, _)| free)
    }

    pub(crate) fn below_vram_reserve(&self) -> bool {
        self.available_vram_bytes
            .is_some_and(|free| free < VRAM_RESERVE)
    }
}

/// Footprint of one additional slot and slot counts with a measured speedup
/// and no additional failures for this model.
pub struct ModelSlots<'a> {
    pub kv_bytes_per_slot: u64,
    pub host_ram_bytes_per_slot: Option<u64>,
    pub proven_counts: &'a [usize],
}

impl ModelSlots<'_> {
    pub(crate) fn ram_reserve(&self, slots: usize) -> u64 {
        let per_slot = self
            .host_ram_bytes_per_slot
            .filter(|cost| *cost > 0)
            .unwrap_or(DEFAULT_RAM_PER_SLOT);
        RAM_FLOOR.saturating_add(per_slot.saturating_mul(slots.saturating_sub(1) as u64))
    }

    pub(crate) fn vram_slots(&self, hardware: &SlotHardware) -> usize {
        if !hardware.self_host || !hardware.on_gpu || hardware.latency_rising {
            return 1;
        }
        let additional = hardware
            .available_vram_bytes
            .and_then(|vram| vram.checked_sub(VRAM_RESERVE))
            .and_then(|spare| spare.checked_div(self.kv_bytes_per_slot))
            .unwrap_or(0);
        self.largest_proven(|count| (count - 1) as u64 <= additional)
    }

    fn largest_proven(&self, fits: impl Fn(usize) -> bool) -> usize {
        self.proven_counts
            .iter()
            .copied()
            .filter(|count| *count > 1 && fits(*count))
            .max()
            .unwrap_or(1)
    }
}

pub fn parallel_slots(hardware: &SlotHardware, model: &ModelSlots<'_>) -> usize {
    let Some(free) = hardware.known_free_ram() else {
        return 1;
    };
    let vram_slots = model.vram_slots(hardware);
    model.largest_proven(|count| count <= vram_slots && free >= model.ram_reserve(count))
}

/// Require sustained pressure before restarting a healthy server. A recovered
/// or unavailable sample clears the pending signal.
#[derive(Default)]
pub(crate) struct RamPressure {
    was_low: bool,
}

impl RamPressure {
    pub(crate) fn observe(&mut self, free: Option<u64>, reserve: u64) -> Option<u64> {
        let low = free.filter(|free| *free < reserve);
        let was_low = std::mem::replace(&mut self.was_low, low.is_some());
        low.filter(|_| was_low)
    }
}

/// Compare consecutive groups at the same load to avoid reacting to one short
/// batch or to a cache dependency that temporarily leaves slots idle.
pub(crate) struct DispatchWidth {
    current: usize,
    allowed: Vec<usize>,
    previous: Option<(f64, f64, f64)>,
    samples: usize,
    totals: [f64; 4],
    settle: usize,
    check_latency: bool,
}

pub(crate) struct DispatchSample {
    pub width: usize,
    pub rows: usize,
    pub failures: usize,
    pub elapsed: f64,
    pub request_seconds: f64,
    pub pressure: bool,
}

impl DispatchWidth {
    pub(crate) fn new(allowed: Vec<usize>, check_latency: bool) -> Self {
        Self {
            current: 0,
            allowed,
            previous: None,
            samples: 0,
            totals: [0.0; 4],
            settle: 0,
            check_latency,
        }
    }

    pub(crate) fn width(&self) -> usize {
        self.allowed[self.current]
    }

    #[cfg(debug_assertions)]
    pub(crate) fn start_at(&mut self, width: usize) {
        if let Some(index) = self.allowed.iter().position(|allowed| *allowed == width) {
            self.current = index;
        }
    }

    pub(crate) fn observe(&mut self, sample: DispatchSample) {
        if sample.pressure {
            let half = self.width().div_ceil(2);
            while self.width() > half {
                self.current -= 1;
            }
            self.previous = None;
            self.samples = 0;
            self.totals = [0.0; 4];
            self.settle = 4;
            return;
        }
        if sample.width != self.width() || self.allowed.len() == 1 {
            return;
        }
        self.samples += 1;
        self.totals[0] += sample.rows as f64;
        self.totals[1] += sample.failures as f64;
        self.totals[2] += sample.elapsed;
        self.totals[3] += sample.request_seconds;
        if self.samples < 3 {
            return;
        }
        let [rows, failures, elapsed, latency] = std::mem::take(&mut self.totals);
        self.samples = 0;
        let measured = (
            (rows - failures) / elapsed.max(f64::EPSILON),
            latency / rows.max(1.0),
            failures / rows.max(1.0),
        );
        if let Some((throughput, latency, failures)) = self.previous {
            let slower = measured.0 < throughput * 1.05;
            let latency_rising = self.check_latency && measured.1 > latency * 1.5;
            if slower || latency_rising || measured.2 > failures + 0.02 {
                self.current = self.current.saturating_sub(1);
                self.previous = None;
                self.settle = 2;
                return;
            }
        }
        if self.settle > 0 {
            self.settle -= 1;
        } else if self.current + 1 < self.allowed.len() {
            self.current += 1;
            self.previous = Some(measured);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_desktop_still_admits_four_proven_cuda_slots() {
        let hardware = SlotHardware {
            self_host: true,
            on_gpu: true,
            available_vram_bytes: Some(3 * GIB),
            total_ram_bytes: Some(91 * GIB),
            available_ram_bytes: Some(9 * GIB),
            latency_rising: false,
        };
        let model = ModelSlots {
            kv_bytes_per_slot: 192 << 20,
            host_ram_bytes_per_slot: Some(108 << 20),
            proven_counts: &[1, 2, 4],
        };
        assert_eq!(parallel_slots(&hardware, &model), 4);
    }

    #[test]
    fn laptop_uses_absolute_reserve_and_picks_proven_counts() {
        let mut hardware = SlotHardware {
            self_host: true,
            on_gpu: true,
            available_vram_bytes: Some(3 * GIB),
            total_ram_bytes: Some(16 * GIB),
            available_ram_bytes: Some(6 * GIB),
            latency_rising: false,
        };
        let mut model = ModelSlots {
            kv_bytes_per_slot: 192 << 20,
            host_ram_bytes_per_slot: None,
            proven_counts: &[1, 2, 4],
        };
        assert_eq!(parallel_slots(&hardware, &model), 4);
        hardware.available_ram_bytes = Some(RAM_FLOOR + 3 * DEFAULT_RAM_PER_SLOT);
        assert_eq!(parallel_slots(&hardware, &model), 4);
        hardware.available_ram_bytes = hardware.available_ram_bytes.map(|free| free - 1);
        assert_eq!(parallel_slots(&hardware, &model), 2);
        hardware.available_ram_bytes = Some(RAM_FLOOR + DEFAULT_RAM_PER_SLOT - 1);
        assert_eq!(parallel_slots(&hardware, &model), 1);

        hardware.available_ram_bytes = Some(RAM_FLOOR + 3 * (108 << 20));
        assert_eq!(parallel_slots(&hardware, &model), 2);
        model.host_ram_bytes_per_slot = Some(108 << 20);
        assert_eq!(parallel_slots(&hardware, &model), 4);

        hardware.available_ram_bytes = None;
        assert_eq!(parallel_slots(&hardware, &model), 1);
    }

    #[test]
    fn follows_live_resource_margins_and_model_evidence() {
        let mut hardware = SlotHardware {
            self_host: true,
            on_gpu: true,
            available_vram_bytes: Some(5 * GIB),
            available_ram_bytes: Some(8 * GIB),
            total_ram_bytes: Some(32 * GIB),
            latency_rising: false,
        };
        let model = ModelSlots {
            kv_bytes_per_slot: GIB,
            host_ram_bytes_per_slot: None,
            proven_counts: &[2, 4],
        };
        assert_eq!(parallel_slots(&hardware, &model), 4);
        hardware.available_vram_bytes = Some(5 * GIB - 1);
        assert_eq!(parallel_slots(&hardware, &model), 2);
        hardware.latency_rising = true;
        assert_eq!(parallel_slots(&hardware, &model), 1);
        hardware.latency_rising = false;
        hardware.on_gpu = false;
        assert_eq!(parallel_slots(&hardware, &model), 1);
        hardware.on_gpu = true;
        hardware.self_host = false;
        assert_eq!(parallel_slots(&hardware, &model), 1);
    }

    #[test]
    fn ram_pressure_requires_two_consecutive_low_readings_at_the_current_width() {
        let model = ModelSlots {
            kv_bytes_per_slot: 192 << 20,
            host_ram_bytes_per_slot: Some(108 << 20),
            proven_counts: &[1, 2, 4],
        };
        let mut pressure = RamPressure::default();
        let reserve = model.ram_reserve(4);
        let low = Some(reserve - 1);
        assert_eq!(pressure.observe(low, reserve), None);
        assert_eq!(pressure.observe(Some(reserve), reserve), None);
        assert_eq!(pressure.observe(low, reserve), None);
        assert_eq!(pressure.observe(None, reserve), None);
        assert_eq!(pressure.observe(low, reserve), None);
        assert_eq!(pressure.observe(low, reserve), low);
        assert_eq!(pressure.observe(low, model.ram_reserve(2)), None);
    }

    #[test]
    fn width_rises_with_throughput_and_drops_with_pressure_or_latency() {
        let mut dispatch = DispatchWidth::new(vec![1, 2, 4], true);
        let sample = |width, elapsed, request_seconds, pressure| DispatchSample {
            width,
            rows: width * 10,
            failures: 0,
            elapsed,
            request_seconds,
            pressure,
        };
        for _ in 0..3 {
            dispatch.observe(sample(1, 1.0, 1.0, false));
        }
        assert_eq!(dispatch.width(), 2);
        for _ in 0..3 {
            dispatch.observe(sample(2, 1.1, 2.2, false));
        }
        assert_eq!(dispatch.width(), 4);
        for _ in 0..3 {
            dispatch.observe(sample(4, 1.8, 7.2, false));
        }
        assert_eq!(dispatch.width(), 2);
        dispatch.observe(sample(2, 0.5, 0.5, true));
        assert_eq!(dispatch.width(), 1);
    }
}
