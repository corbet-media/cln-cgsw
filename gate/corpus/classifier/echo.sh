#!/bin/sh
# Test classifier: keeps what it was asked in the file named by CGSW_TEST_CLASSIFIER_SEEN
cat > "${CGSW_TEST_CLASSIFIER_SEEN:?}"
echo '{"p_yes": 0.0}'
