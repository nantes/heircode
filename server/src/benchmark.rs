use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct BenchmarkResult {
    pub name: String,
    pub iterations: u32,
    pub total_time: Duration,
    pub avg_time_ns: u64,
    pub ops_per_sec: f64,
}

impl BenchmarkResult {
    pub fn new(name: String, iterations: u32, total_time: Duration) -> Self {
        let avg_ns = total_time.as_nanos() as u64 / iterations as u64;
        let ops_per_sec = iterations as f64 / total_time.as_secs_f64();
        Self {
            name,
            iterations,
            total_time,
            avg_time_ns: avg_ns,
            ops_per_sec,
        }
    }

    pub fn print(&self) {
        println!(
            "{:30} | {:>8} iters | {:>10.3} ms | {:>12} ns/op | {:>12.0} ops/s",
            self.name,
            self.iterations,
            self.total_time.as_secs_f64() * 1000.0,
            self.avg_time_ns,
            self.ops_per_sec
        );
    }
}

pub struct BenchmarkRunner {
    results: Vec<BenchmarkResult>,
}

impl Default for BenchmarkRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl BenchmarkRunner {
    pub fn new() -> Self {
        Self { results: vec![] }
    }

    pub fn run<F>(&mut self, name: &str, iterations: u32, f: F)
    where
        F: Fn(),
    {
        let start = Instant::now();
        for _ in 0..iterations {
            f();
        }
        let total_time = start.elapsed();
        self.results.push(BenchmarkResult::new(
            name.to_string(),
            iterations,
            total_time,
        ));
    }

    pub fn run_with_param<T, F>(&mut self, name: &str, iterations: u32, param: T, f: F)
    where
        T: Clone,
        F: Fn(T),
    {
        let start = Instant::now();
        for _ in 0..iterations {
            f(param.clone());
        }
        let total_time = start.elapsed();
        self.results.push(BenchmarkResult::new(
            name.to_string(),
            iterations,
            total_time,
        ));
    }

    pub fn print_summary(&self) {
        println!("\n=== Performance Benchmark Results ===");
        println!(
            "{:30} | {:>8} | {:>10} | {:>12} | {:>12}",
            "Benchmark", "Iterations", "Total (ms)", "ns/op", "ops/s"
        );
        println!("{}", "-".repeat(85));
        for result in &self.results {
            result.print();
        }
        println!("{}", "=".repeat(85));
    }

    pub fn get_results(&self) -> &[BenchmarkResult] {
        &self.results
    }
}

#[cfg(test)]
mod benchmarks {
    use super::*;

    #[test]
    fn bench_tick_increment() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Tick increment", 1_000_000, || {
            let mut tick: u64 = 0;
            tick += 1;
        });
        runner.print_summary();
    }

    #[test]
    fn bench_option_some_check() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Option check (Some)", 1_000_000, || {
            let opt: Option<i32> = Some(42);
            if opt.is_some() {
                let _ = opt.unwrap();
            }
        });
        runner.print_summary();
    }

    #[test]
    fn bench_option_none_check() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Option check (None)", 1_000_000, || {
            let opt: Option<i32> = None;
            if opt.is_some() {
                let _ = opt.unwrap();
            }
        });
        runner.print_summary();
    }

    #[test]
    fn bench_vec_push() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Vec::push (small)", 100_000, || {
            let mut v = Vec::with_capacity(10);
            v.push(1);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_vec_with_capacity() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Vec::with_capacity", 100_000, || {
            let _v: Vec<i32> = Vec::with_capacity(100);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_hashmap_insert() {
        use std::collections::HashMap;
        let mut runner = BenchmarkRunner::new();
        runner.run("HashMap::insert", 100_000, || {
            let mut m = HashMap::new();
            m.insert("key".to_string(), 42);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_string_concat() {
        let mut runner = BenchmarkRunner::new();
        runner.run("String::from + push_str", 50_000, || {
            let mut s = String::from("hello");
            s.push_str(" world");
        });
        runner.print_summary();
    }

    #[test]
    fn bench_format_string() {
        let mut runner = BenchmarkRunner::new();
        runner.run("format! macro", 50_000, || {
            let _ = format!("value: {}", 42);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_math_abs() {
        let mut runner = BenchmarkRunner::new();
        runner.run("i32::abs (positive)", 1_000_000, || {
            let _ = 42i32.abs();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_math_abs_negative() {
        let mut runner = BenchmarkRunner::new();
        runner.run("i32::abs (negative)", 1_000_000, || {
            let _ = (-42i32).abs();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_sort_small_vec() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Vec::sort (10 elements)", 50_000, || {
            let mut v = vec![5, 3, 8, 1, 9, 2, 7, 4, 6, 0];
            v.sort();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_filter_collect() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..100).collect();
        runner.run("Iterator filter + collect", 10_000, || {
            let _filtered: Vec<i32> = data.iter().filter(|&&x| x > 50).cloned().collect();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_map_collect() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..100).collect();
        runner.run("Iterator map + collect", 10_000, || {
            let _mapped: Vec<i32> = data.iter().map(|x| x * 2).collect();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_reduce() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..1000).collect();
        runner.run("Iterator sum reduce", 10_000, || {
            let _sum: i32 = data.iter().sum();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_find() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..1000).collect();
        runner.run("Iterator find", 10_000, || {
            let _found = data.iter().find(|&&x| x == 500);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_any() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..1000).collect();
        runner.run("Iterator any", 10_000, || {
            let _found = data.iter().any(|&x| x == 500);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_all() {
        let mut runner = BenchmarkRunner::new();
        let data: Vec<i32> = (0..1000).collect();
        runner.run("Iterator all", 10_000, || {
            let _found = data.iter().all(|&x| x >= 0);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_for_loop() {
        let mut runner = BenchmarkRunner::new();
        runner.run("for loop (1000 iterations)", 10_000, || {
            let mut sum = 0i32;
            for i in 0..1000 {
                sum += i;
            }
        });
        runner.print_summary();
    }

    #[test]
    fn bench_while_loop() {
        let mut runner = BenchmarkRunner::new();
        runner.run("while loop (100 iterations)", 100_000, || {
            let mut i = 0;
            while i < 100 {
                i += 1;
            }
        });
        runner.print_summary();
    }

    #[test]
    fn bench_box_alloc() {
        let mut runner = BenchmarkRunner::new();
        runner.run("Box::new (heap alloc)", 100_000, || {
            let _b = Box::new(42i32);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_rc_clone() {
        use std::rc::Rc;
        let mut runner = BenchmarkRunner::new();
        let rc = Rc::new(42i32);
        runner.run("Rc::clone", 100_000, || {
            let _cloned = Rc::clone(&rc);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_arc_clone() {
        use std::sync::Arc;
        let mut runner = BenchmarkRunner::new();
        let arc = Arc::new(42i32);
        runner.run("Arc::clone", 100_000, || {
            let _cloned = Arc::clone(&arc);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_mutex_lock() {
        use std::sync::Mutex;
        let mut runner = BenchmarkRunner::new();
        let mutex = Mutex::new(42i32);
        runner.run("Mutex::lock (uncontended)", 100_000, || {
            let _guard = mutex.lock().unwrap();
        });
        runner.print_summary();
    }

    #[test]
    fn bench_json_serialize() {
        use serde::{Deserialize, Serialize};
        #[derive(Serialize, Deserialize)]
        struct TestData {
            id: i32,
            name: String,
            values: Vec<i32>,
        }

        let data = TestData {
            id: 1,
            name: "test".to_string(),
            values: vec![1, 2, 3, 4, 5],
        };

        let mut runner = BenchmarkRunner::new();
        runner.run("serde_json::to_string", 10_000, || {
            let _json = serde_json::to_string(&data);
        });
        runner.print_summary();
    }

    #[test]
    fn bench_json_deserialize() {
        use serde::{Deserialize, Serialize};
        #[derive(Serialize, Deserialize)]
        struct TestData {
            id: i32,
            name: String,
            values: Vec<i32>,
        }

        let json = r#"{"id":1,"name":"test","values":[1,2,3,4,5]}"#;

        let mut runner = BenchmarkRunner::new();
        runner.run("serde_json::from_str", 10_000, || {
            let _data: TestData = serde_json::from_str(json).unwrap();
        });
        runner.print_summary();
    }
}

