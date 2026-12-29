package sdk

import (
	"context"
	"io"
	"math"
	"time"
)

// watch cancels a request when the server says nothing for too long.
type watch struct {
	timer   *time.Timer
	timeout time.Duration
}

func newWatch(timeout time.Duration, cancel func()) *watch {
	if timeout <= 0 {
		// Without a limit, the timer never starts.
		timeout = math.MaxInt64
	}
	return &watch{timer: time.AfterFunc(timeout, cancel), timeout: timeout}
}

func (w *watch) start() { w.timer.Reset(w.timeout) }

func (w *watch) stop() { w.timer.Stop() }

// watchedUpload gives more time with each piece of the body that is sent.
type watchedUpload struct {
	io.ReadCloser
	watch *watch
}

func (u *watchedUpload) Read(data []byte) (int, error) {
	u.watch.start()
	return u.ReadCloser.Read(data)
}

// watchedBody counts the time only while it waits for the server.
type watchedBody struct {
	io.ReadCloser
	watch  *watch
	ctx    context.Context
	cancel context.CancelCauseFunc
}

func (b *watchedBody) Read(data []byte) (int, error) {
	b.watch.start()
	count, err := b.ReadCloser.Read(data)
	b.watch.stop()
	if err != nil && err != io.EOF {
		err = failure(b.ctx, err)
	}
	return count, err
}

func (b *watchedBody) Close() error {
	b.watch.stop()
	b.cancel(nil)
	return b.ReadCloser.Close()
}

// failure explains why a request had no answer.
func failure(ctx context.Context, err error) error {
	if cause := context.Cause(ctx); cause != nil {
		err = cause
	}
	return &ConnectionError{withoutAddress(err)}
}
