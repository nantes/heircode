use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::time::{Duration, Instant};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Debug, Clone)]
pub struct LoadTestConfig {
    pub target_url: String,
    pub num_connections: usize,
    pub messages_per_connection: usize,
    pub message_delay_ms: u64,
}

impl Default for LoadTestConfig {
    fn default() -> Self {
        Self {
            target_url: "ws://127.0.0.1:3000/ws".to_string(),
            num_connections: 100,
            messages_per_connection: 10,
            message_delay_ms: 100,
        }
    }
}

#[derive(Debug)]
pub struct LoadTestResult {
    pub total_connections: usize,
    pub successful_connections: usize,
    pub failed_connections: usize,
    pub total_messages_sent: usize,
    pub total_messages_received: usize,
    pub avg_latency_ms: f64,
    pub min_latency_ms: u64,
    pub max_latency_ms: u64,
    pub duration_ms: u64,
    pub requests_per_second: f64,
}

impl Default for LoadTestResult {
    fn default() -> Self {
        Self {
            total_connections: 0,
            successful_connections: 0,
            failed_connections: 0,
            total_messages_sent: 0,
            total_messages_received: 0,
            avg_latency_ms: 0.0,
            min_latency_ms: 0,
            max_latency_ms: 0,
            duration_ms: 0,
            requests_per_second: 0.0,
        }
    }
}

pub struct LoadTester {
    config: LoadTestConfig,
    latencies: Vec<u64>,
}

impl LoadTester {
    pub fn new(config: LoadTestConfig) -> Self {
        Self {
            config,
            latencies: Vec::new(),
        }
    }

    pub async fn run(&mut self) -> LoadTestResult {
        let start_time = Instant::now();
        let mut successful = 0usize;
        let mut failed = 0usize;
        let mut total_sent = 0usize;
        let mut total_received = 0usize;

        println!(
            "Starting load test with {} concurrent connections...",
            self.config.num_connections
        );

        let connections: Vec<_> = (0..self.config.num_connections)
            .map(|i| self.run_connection(i))
            .collect();

        let results = futures_util::future::join_all(connections).await;

        for (sent, received, conn_latencies, success) in results {
            if success {
                successful += 1;
            } else {
                failed += 1;
            }
            total_sent += sent;
            total_received += received;
            self.latencies.extend(conn_latencies);
        }

        let duration = start_time.elapsed();

        let (avg, min, max) = if !self.latencies.is_empty() {
            let sum: u64 = self.latencies.iter().sum();
            let avg = sum as f64 / self.latencies.len() as f64;
            let min = *self.latencies.iter().min().unwrap();
            let max = *self.latencies.iter().max().unwrap();
            (avg, min, max)
        } else {
            (0.0, 0, 0)
        };

        let requests_per_second = total_sent as f64 / duration.as_secs_f64();

        LoadTestResult {
            total_connections: self.config.num_connections,
            successful_connections: successful,
            failed_connections: failed,
            total_messages_sent: total_sent,
            total_messages_received: total_received,
            avg_latency_ms: avg,
            min_latency_ms: min,
            max_latency_ms: max,
            duration_ms: duration.as_millis() as u64,
            requests_per_second,
        }
    }

    async fn run_connection(&self, id: usize) -> (usize, usize, Vec<u64>, bool) {
        let mut sent = 0usize;
        let mut received = 0usize;
        let mut latencies = Vec::new();
        let mut success = true;

        let url = &self.config.target_url;
        let delay = Duration::from_millis(self.config.message_delay_ms);

        let msg_start = Instant::now();

        match connect_async(url).await {
            Ok((ws_stream, _)) => {
                let (mut write, mut read) = ws_stream.split();

                for _ in 0..self.config.messages_per_connection {
                    let msg = json!({
                        "type": "matchmaking_join",
                        "payload": {
                            "mode": "bot",
                            "tier": (id % 4 + 1)
                        }
                    });

                    if write.send(Message::Text(msg.to_string())).await.is_ok() {
                        sent += 1;

                        tokio::time::sleep(delay).await;
                    }
                }

                while let Ok(Some(Ok(msg))) =
                    tokio::time::timeout(Duration::from_secs(5), read.next()).await
                {
                    if let Message::Text(_text) = msg {
                        let latency = msg_start.elapsed().as_millis() as u64;
                        latencies.push(latency);
                        received += 1;
                    }
                }
            }
            Err(e) => {
                eprintln!("Connection {} failed: {}", id, e);
                success = false;
            }
        }

        (sent, received, latencies, success)
    }
}

pub fn print_results(result: &LoadTestResult) {
    println!("\n========== LOAD TEST RESULTS ==========");
    println!("Total Connections:     {}", result.total_connections);
    println!(
        "Successful:           {} ({:.1}%)",
        result.successful_connections,
        result.successful_connections as f64 / result.total_connections as f64 * 100.0
    );
    println!(
        "Failed:               {} ({:.1}%)",
        result.failed_connections,
        result.failed_connections as f64 / result.total_connections as f64 * 100.0
    );
    println!("-------------------------------------");
    println!("Messages Sent:        {}", result.total_messages_sent);
    println!("Messages Received:    {}", result.total_messages_received);
    println!("-------------------------------------");
    println!("Avg Latency:          {:.2} ms", result.avg_latency_ms);
    println!("Min Latency:          {} ms", result.min_latency_ms);
    println!("Max Latency:          {} ms", result.max_latency_ms);
    println!("-------------------------------------");
    println!("Duration:             {} ms", result.duration_ms);
    println!("Requests/Second:      {:.2}", result.requests_per_second);
    println!("=====================================\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = LoadTestConfig::default();
        assert_eq!(config.num_connections, 100);
        assert_eq!(config.messages_per_connection, 10);
    }

    #[test]
    fn test_default_result() {
        let result = LoadTestResult::default();
        assert_eq!(result.total_connections, 0);
        assert_eq!(result.successful_connections, 0);
    }

    #[tokio::test]
    async fn test_load_tester_creation() {
        let config = LoadTestConfig {
            target_url: "ws://127.0.0.1:3000/ws".to_string(),
            num_connections: 5,
            messages_per_connection: 2,
            message_delay_ms: 50,
        };
        let tester = LoadTester::new(config);
        assert_eq!(tester.config.num_connections, 5);
    }
}

