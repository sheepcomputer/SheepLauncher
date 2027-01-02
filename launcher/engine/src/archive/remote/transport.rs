use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use ureq::{
    Agent, Error,
    config::Config,
    unversioned::{
        resolver::DefaultResolver,
        transport::{
            Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers,
            NextTimeout, RustlsConnector, ShutdownHandle, SocksConnector, Transport,
        },
    },
};

pub(super) fn agent(config: Config) -> Agent {
    let connector =
        ().chain(SocksConnector::default())
            .chain(ConnectProxyConnector::default())
            .chain(Tcp)
            .chain(RustlsConnector::default());
    Agent::with_parts(config, connector, DefaultResolver::default())
}

#[derive(Debug)]
struct Tcp;

impl<In: Transport> Connector<In> for Tcp {
    type Out = Either<In, Socket>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        if let Some(proxy) = chained {
            return Ok(Some(Either::A(proxy)));
        }
        let start = Instant::now();
        let mut last_error = io::Error::from(io::ErrorKind::ConnectionRefused);
        for (index, address) in details.addrs.iter().enumerate() {
            let remaining = details.timeout.after.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                return Err(Error::Timeout(details.timeout.reason));
            }
            let addresses_left = details.addrs.len() - index;
            let timeout = remaining / addresses_left as u32;
            let stream = match TcpStream::connect_timeout(address, timeout) {
                Ok(stream) => stream,
                Err(error) => {
                    last_error = error;
                    continue;
                }
            };
            stream.set_nodelay(details.config.no_delay())?;
            stream.set_nonblocking(true)?;
            let connection = Arc::new(Connection {
                stream,
                stopped: AtomicBool::new(false),
            });
            (details.register_shutdown)(Arc::downgrade(&connection) as _)?;
            return Ok(Some(Either::B(Socket {
                connection,
                buffers: LazyBuffers::new(
                    details.config.input_buffer_size(),
                    details.config.output_buffer_size(),
                ),
            })));
        }
        Err(last_error.into())
    }
}

#[derive(Debug)]
struct Connection {
    stream: TcpStream,
    stopped: AtomicBool,
}

impl ShutdownHandle for Connection {
    fn shutdown(&self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Connection {
    // Winsock shutdown can leave a blocking receive pending during TLS.
    // Poll the nonblocking socket while respecting ureq's original deadline.
    fn io(
        &self,
        timeout: NextTimeout,
        mut operation: impl FnMut(&TcpStream) -> io::Result<usize>,
    ) -> Result<usize, Error> {
        let start = Instant::now();
        loop {
            if self.stopped.load(Ordering::Acquire) {
                return Err(io::Error::from(io::ErrorKind::ConnectionAborted).into());
            }
            let remaining = timeout.after.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                return Err(Error::Timeout(timeout.reason));
            }
            match operation(&self.stream) {
                Ok(count) => return Ok(count),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(remaining.min(Duration::from_millis(10)));
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

#[derive(Debug)]
struct Socket {
    connection: Arc<Connection>,
    buffers: LazyBuffers,
}

impl Transport for Socket {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let mut output = &self.buffers.output()[..amount];
        let timeout = timeout.for_write();
        let start = Instant::now();
        while !output.is_empty() {
            let count = self.connection.io(
                NextTimeout {
                    after: timeout.after.saturating_sub(start.elapsed()).into(),
                    ..timeout
                },
                |mut stream| stream.write(output),
            )?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero).into());
            }
            output = &output[count..];
        }
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let input = self.buffers.input_append_buf();
        let count = self
            .connection
            .io(timeout.for_read(), |mut stream| stream.read(input))?;
        self.buffers.input_appended(count);
        Ok(count != 0)
    }

    fn is_open(&mut self) -> bool {
        // Archive transfers use an agent for a single request.
        false
    }
}
