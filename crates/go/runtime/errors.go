package sdk

import (
	"errors"
	"fmt"
	"net/http"
	"strings"
)

// The usual reasons of an [APIError], to compare with errors.Is.
var (
	// ErrBadRequest is 400 or 422: the values of the call are not valid.
	ErrBadRequest = errors.New("bad request")
	// ErrNotAuthenticated is 401: the credential is missing or not valid.
	ErrNotAuthenticated = errors.New("not authenticated")
	// ErrNotAllowed is 403: the credential does not give access.
	ErrNotAllowed = errors.New("not allowed")
	// ErrNotFound is 404.
	ErrNotFound = errors.New("not found")
	// ErrConflict is 409.
	ErrConflict = errors.New("conflict")
	// ErrTooManyRequests is 429, after the retries.
	ErrTooManyRequests = errors.New("too many requests")
	// ErrServer is 500 or higher.
	ErrServer = errors.New("server error")
)

// longestText is how much of an answer the text of an error shows.
const longestText = 500

// APIError is an answer with an error status.
type APIError struct {
	StatusCode int
	Header     http.Header
	Body       []byte
}

func (e *APIError) Error() string {
	text := strings.ToValidUTF8(string(e.Body[:min(len(e.Body), longestText)]), "")
	return fmt.Sprintf("HTTP %d: %s", e.StatusCode, text)
}

// Is compares the status with the errors of this package.
func (e *APIError) Is(target error) bool {
	switch e.StatusCode {
	case http.StatusBadRequest, http.StatusUnprocessableEntity:
		return target == ErrBadRequest
	case http.StatusUnauthorized:
		return target == ErrNotAuthenticated
	case http.StatusForbidden:
		return target == ErrNotAllowed
	case http.StatusNotFound:
		return target == ErrNotFound
	case http.StatusConflict:
		return target == ErrConflict
	case http.StatusTooManyRequests:
		return target == ErrTooManyRequests
	}
	return e.StatusCode >= http.StatusInternalServerError && target == ErrServer
}

// ConnectionError means that the API could not be reached, or did not answer in time.
type ConnectionError struct{ Err error }

func (e *ConnectionError) Error() string { return "no connection: " + e.Err.Error() }

// Unwrap returns the cause.
func (e *ConnectionError) Unwrap() error { return e.Err }

// UnexpectedReplyError is an answer that the document of the API does not describe.
type UnexpectedReplyError struct {
	Body []byte
	Err  error
}

func (e *UnexpectedReplyError) Error() string {
	return "the answer is not as documented: " + e.Err.Error()
}

// Unwrap returns the cause.
func (e *UnexpectedReplyError) Unwrap() error { return e.Err }
