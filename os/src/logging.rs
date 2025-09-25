#![allow(dead_code)]
#![allow(unused)]
use log::{error, warn, info, debug, trace, Record, Level, Metadata};
use log::{SetLoggerError, LevelFilter};
use crate::println;
struct RcoreLogger;

impl log::Log for RcoreLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }
    
    fn log(&self, record: &Record) {
        //color
        if self.enabled(record.metadata()) {
            let color = match record.level() {
                Level::Error => 31,
                Level::Warn => 93,
                Level::Info => 34,
                Level::Debug => 32,
                Level::Trace => 90,
            };
            println!("\x1b[{}m[{}]  {}\x1b[0m", color, record.level(), record.args());
        }
    }
    
    fn flush(&self) {}
}


pub fn init(){
    static LOGGER: RcoreLogger = RcoreLogger;
    log::set_logger(&LOGGER)
        .map(|()| log::set_max_level(match option_env!("LOG") {
            Some("ERROR") => LevelFilter::Error,
            Some("WARN") => LevelFilter::Warn,
            Some("INFO") => LevelFilter::Info,
            Some("DEBUG") => LevelFilter::Debug,
            Some("TRACE") => LevelFilter::Trace,
            _ => LevelFilter::Off,
        }))
        .expect("Failed to set logger");
}
