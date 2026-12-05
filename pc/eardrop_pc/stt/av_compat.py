"""faster-whisper 1.2.1 audio compatibility with PyAV 19."""


class _Av19Proxy:
    def __init__(self, module):
        self._module = module

    def __getattr__(self, name):
        return getattr(self._module, name)

    def open(self, *args, **kwargs):
        # faster-whisper 1.2.1 passes the removed metadata_errors argument.
        if 'metadata_errors' in kwargs:
            if kwargs.pop('metadata_errors') != 'ignore':
                raise TypeError('unsupported metadata_errors option for PyAV 19')
        return self._module.open(*args, **kwargs)


def _configure_audio(audio, av):
    try:
        major = int(av.__version__.split('.', 1)[0])
    except (AttributeError, ValueError):
        return
    if major >= 19 and not isinstance(audio.av, _Av19Proxy):
        audio.av = _Av19Proxy(av)


def configure():
    import av
    import faster_whisper.audio as audio
    _configure_audio(audio, av)
