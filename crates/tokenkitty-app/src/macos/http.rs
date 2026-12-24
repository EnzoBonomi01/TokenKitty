//! One HTTPS request through the system's network stack, with the Mac's proxies and certificates.
use block2::{DynBlock, RcBlock};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
    NSURLSessionDelegate, NSURLSessionTask, NSURLSessionTaskDelegate,
};
use std::sync::mpsc;
use std::time::Duration;

const MAX_BODY: usize = 256 * 1024;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and StayOnHost does not implement Drop.
    #[unsafe(super(NSObject))]
    struct StayOnHost;

    unsafe impl NSObjectProtocol for StayOnHost {}
    unsafe impl NSURLSessionDelegate for StayOnHost {}

    unsafe impl NSURLSessionTaskDelegate for StayOnHost {
        // The headers carry the user's login, so a redirect never takes them to another address.
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn refuse_redirect(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            _request: &NSURLRequest,
            done: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            done.call((std::ptr::null_mut(),));
        }
    }
);

/// Status and body of a GET. Waits for the answer, so it never runs on the main thread.
pub fn get(url: &str, headers: &[(&str, &str)]) -> Option<(u32, Vec<u8>)> {
    autoreleasepool(|_| {
        let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        config.setTimeoutIntervalForRequest(8.0);
        config.setTimeoutIntervalForResource(20.0);
        // SAFETY: NSObject's plain initializer.
        let delegate: Retained<StayOnHost> = unsafe { msg_send![StayOnHost::alloc(), init] };
        // SAFETY: without a queue the session makes a serial one of its own.
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &config,
                Some(ProtocolObject::from_ref(&*delegate)),
                None,
            )
        };
        let request =
            NSMutableURLRequest::requestWithURL(&*NSURL::URLWithString(&NSString::from_str(url))?);
        for (name, value) in headers {
            request.setValue_forHTTPHeaderField(
                Some(&NSString::from_str(value)),
                &NSString::from_str(name),
            );
        }

        let (answer, wait) = mpsc::channel();
        let done = RcBlock::new(
            move |body: *mut NSData, response: *mut NSURLResponse, _error: *mut NSError| {
                // SAFETY: both are null or valid while the block runs.
                let (body, response) = unsafe { (body.as_ref(), response.as_ref()) };
                let result = body.zip(response).and_then(|(body, response)| {
                    let status = response.downcast_ref::<NSHTTPURLResponse>()?.statusCode();
                    (body.len() <= MAX_BODY).then(|| (status as u32, body.to_vec()))
                });
                let _ = answer.send(result);
            },
        );
        // SAFETY: the block only owns the channel, which may be used from any thread.
        unsafe { session.dataTaskWithRequest_completionHandler(&request, &done) }.resume();
        let result = wait.recv_timeout(Duration::from_secs(25)).ok().flatten();
        session.invalidateAndCancel();
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn sends_the_headers_and_never_follows_a_redirect() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let target = format!("{address}/elsewhere");
        let requests = std::thread::spawn(move || {
            let answers = [
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_owned(),
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ),
            ];
            answers.map(|answer| {
                let (mut stream, _) = server.accept().unwrap();
                let mut request = vec![0; 4096];
                let len = stream.read(&mut request).unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
                String::from_utf8_lossy(&request[..len]).into_owned()
            })
        });

        let headers = [("Authorization", "Bearer synthetic"), ("X-Test", "1")];
        assert_eq!(get(&address, &headers), Some((200, b"{}".to_vec())));
        assert_eq!(get(&address, &headers), Some((302, Vec::new())));
        let [first, _] = requests.join().unwrap();
        assert!(first.starts_with("GET / HTTP/1.1"), "{first}");
        assert!(first.contains("Authorization: Bearer synthetic"), "{first}");
        assert!(first.contains("X-Test: 1"), "{first}");
    }
}
